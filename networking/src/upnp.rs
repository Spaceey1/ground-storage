use std::net::{Ipv4Addr, SocketAddrV4};

use igd::search_gateway;
use local_ip_address::local_ip;
use smol::future::race;

use crate::ConnectionGuard;
/// Holds a UPnP port forwarding; the mapping is removed when this guard is dropped.
pub struct UPnpGuard {
    message_channel: smol::channel::Sender<()>,
    port: u16,
    addr: Ipv4Addr,
    gateway: igd::Gateway,
}

impl ConnectionGuard for UPnpGuard {
    fn get_port(&self) -> u16 {
        self.port
    }
    fn get_addr(&self) -> String {
        self.addr.to_string()
    }
}

impl Drop for UPnpGuard {
    fn drop(&mut self) {
        let _ = self
            .gateway
            .remove_port(igd::PortMappingProtocol::TCP, self.port);
        let _ = self.message_channel.send_blocking(());
    }
}

enum RaceOutcome {
    Stop,
    Refresh,
}

#[inline]
fn add_predefined_port(gateway: &igd::Gateway, port: u16) -> Result<(), igd::AddPortError> {
    gateway.add_port(
        igd::PortMappingProtocol::TCP,
        port,
        SocketAddrV4::new(
            local_ip().unwrap().to_string().parse::<Ipv4Addr>().unwrap(),
            port,
        ),
        port as u32,
        "",
    )
}

/// Discovers a UPnP gateway and opens `preferred_port`, keeping the mapping refreshed.
pub fn add_port(preffered_port: u16) -> Result<UPnpGuard, igd::Error> {
    let gateway = search_gateway(Default::default())?;
    add_predefined_port(&gateway, preffered_port)?;
    let gateway2 = gateway.clone();
    let public_ip = gateway.get_external_ip()?;

    let (send, recv) = smol::channel::unbounded::<()>();
    smol::spawn(async move {
        loop {
            let outcome = race(
                async {
                    smol::Timer::after(std::time::Duration::from_secs(60)).await;
                    RaceOutcome::Refresh
                },
                async {
                    let _ = recv.recv().await;
                    RaceOutcome::Stop
                },
            )
            .await;
            match outcome {
                RaceOutcome::Stop => return,
                RaceOutcome::Refresh => {
                    let _ = add_predefined_port(&gateway, preffered_port).inspect_err(|e| {
                        eprintln!("Error while refreshing upnp connection: {}", e)
                    });
                }
            }
        }
    })
    .detach();
    Ok(UPnpGuard {
        addr: public_ip,
        port: preffered_port,
        message_channel: send,
        gateway: gateway2,
    })
}
