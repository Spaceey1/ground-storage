use easy_upnp::{UpnpConfig, add_ports, delete_ports};
use smol::future::race;
pub struct PortGuard {
    message_channel: smol::channel::Sender<()>,
    pub port: u16,
}

enum RaceOutcome {
    Stop,
    Refresh,
}

impl Drop for PortGuard {
    fn drop(&mut self) {
        let _ = delete_ports([get_config(self.port)]).next().unwrap();
        let _ = self.message_channel.send_blocking(());
    }
}

fn get_config(port: u16) -> UpnpConfig {
    UpnpConfig {
        port,
        address: None,
        protocol: easy_upnp::PortMappingProtocol::TCP,
        duration: 60 * 5, // 5 minutes,
        comment: "".into(),
    }
}

pub fn add_port(preffered_port: u16) -> Result<PortGuard, easy_upnp::Error> {
    let mut port: u16 = preffered_port;
    while add_ports([get_config(port)])
        .next()
        .unwrap()
        .inspect_err(|e| {
            eprintln!("{}", e);
        })
        .is_err()
    {
        port += 1;
        println!("+1 {}", port)
    }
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
                    let _ = add_ports([get_config(port)])
                        .next()
                        .unwrap()
                        .inspect_err(|e| {
                            eprintln!("Error while refreshing upnp connection: {}", e)
                        });
                }
            }
        }
    })
    .detach();
    Ok(PortGuard {
        port,
        message_channel: send,
    })
}
