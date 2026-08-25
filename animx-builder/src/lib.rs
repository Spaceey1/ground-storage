#[cfg(test)]
mod tests;
use std::fmt;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimTypeId {
    Int = 10,
    Float = 21,
    String = 39,
}

#[derive(Debug)]
pub enum AnimError {
    EncodingError(String),
}

impl fmt::Display for AnimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnimError::EncodingError(msg) => write!(f, "Encoding error: {}", msg),
        }
    }
}

impl std::error::Error for AnimError {}

/// Encodes an integer into a 7-bit variable-length byte format.
fn write_7bit_encoded_int(mut n: usize) -> Vec<u8> {
    let mut result = Vec::new();
    loop {
        let mut byte_val = (n & 0x7F) as u8;
        n >>= 7;

        if n != 0 {
            byte_val |= 0x80;
        }

        result.push(byte_val);

        if n == 0 {
            break;
        }
    }
    result
}

fn encode_anim_string(s: &str, is_value: bool) -> Vec<u8> {
    let mut buf = Vec::new();
    if is_value {
        buf.push(1);
    }
    buf.extend(write_7bit_encoded_int(s.len()));
    buf.extend_from_slice(s.as_bytes());
    buf
}

/// Trait defining supported keyframe value types.
pub trait AnimValue: Send + Sync {
    fn type_code() -> AnimTypeId;
    fn encode_value(&self) -> Vec<u8>;
}

impl AnimValue for String {
    fn type_code() -> AnimTypeId {
        AnimTypeId::String
    }
    fn encode_value(&self) -> Vec<u8> {
        encode_anim_string(self, true)
    }
}

impl AnimValue for &str {
    fn type_code() -> AnimTypeId {
        AnimTypeId::String
    }
    fn encode_value(&self) -> Vec<u8> {
        encode_anim_string(self, true)
    }
}

impl AnimValue for i32 {
    fn type_code() -> AnimTypeId {
        AnimTypeId::Int
    }
    fn encode_value(&self) -> Vec<u8> {
        self.to_le_bytes().to_vec()
    }
}

impl AnimValue for f32 {
    fn type_code() -> AnimTypeId {
        AnimTypeId::Float
    }
    fn encode_value(&self) -> Vec<u8> {
        self.to_le_bytes().to_vec()
    }
}

#[derive(Debug, Clone)]
pub struct KeyFrame<T: AnimValue> {
    pub position: f32,
    pub value: T,
}

impl<T: AnimValue> KeyFrame<T> {
    pub fn encode_keyframe(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&self.position.to_le_bytes());
        buf.extend(self.value.encode_value());
        buf
    }
}

pub trait AnimationTrackWrapper {
    fn encode_track(&self) -> Result<Vec<u8>, AnimError>;
    fn get_track_duration(&self) -> f32;
}

#[derive(Debug, Clone)]
pub struct AnimationTrack<T: AnimValue> {
    pub node: String,
    pub property: String,
    pub keyframes: Vec<KeyFrame<T>>,
}

impl<T: AnimValue> AnimationTrackWrapper for AnimationTrack<T> {
    fn get_track_duration(&self) -> f32 {
        self.keyframes.last().map_or(0.0, |k| k.position)
    }

    fn encode_track(&self) -> Result<Vec<u8>, AnimError> {
        let mut buf = Vec::new();
        buf.push(1); // Track type

        if self.keyframes.is_empty() {
            // Write a dummy keyframe for empty tracks
            buf.push(39); // String type
            buf.extend(encode_anim_string(&self.node, false));
            buf.extend(encode_anim_string(&self.property, false));
            buf.extend(write_7bit_encoded_int(1)); // Keyframe count = 1

            let dummy = KeyFrame {
                position: 0.0,
                value: "No results".to_string(),
            };
            buf.extend(dummy.encode_keyframe());
            return Ok(buf);
        }

        buf.push(T::type_code() as u8);
        buf.extend(encode_anim_string(&self.node, false));
        buf.extend(encode_anim_string(&self.property, false));
        buf.extend(write_7bit_encoded_int(self.keyframes.len()));

        for keyframe in &self.keyframes {
            buf.extend(keyframe.encode_keyframe());
        }

        Ok(buf)
    }
}

#[derive(Default)]
pub struct Animation {
    pub tracks: Vec<Box<dyn AnimationTrackWrapper + Sync + Send>>,
}

impl Animation {
    pub fn new() -> Self {
        Self { tracks: Vec::new() }
    }

    pub fn encode_animation(&self, animation_name: &str) -> Result<Vec<u8>, AnimError> {
        let mut buf = Vec::new();

        // Header
        buf.extend(encode_anim_string("AnimX", false));

        // Version
        buf.extend_from_slice(&1i32.to_le_bytes());

        // Track count
        buf.extend(write_7bit_encoded_int(self.tracks.len()));

        // Calculate max duration
        let max_duration = self
            .tracks
            .iter()
            .map(|t| t.get_track_duration())
            .fold(0.0f32, f32::max);

        buf.extend_from_slice(&max_duration.to_le_bytes());

        // Animation name
        buf.extend(encode_anim_string(animation_name, false));

        // Encoding type (0 is default binary reader)
        buf.push(0);

        for track in &self.tracks {
            let track_bytes = track.encode_track()?;
            buf.extend(track_bytes);
        }

        Ok(buf)
    }
    pub fn add_track_from_iter<T: AnimValue + 'static>(
        mut self,
        iter: impl Iterator<Item = T>,
        node: String,
        property: String,
    ) -> Self {
        let track = track_from_iter(iter, node, property);

        self.tracks.push(Box::new(track));
        self
    }
}

pub fn track_from_iter<T: AnimValue>(iter: impl Iterator<Item = T>, node: String, property: String) -> AnimationTrack<T> {
    let iter = iter.enumerate().map(|(i, v)| KeyFrame {
        position: i as f32,
        value: v,
    });
    AnimationTrack { node, property, keyframes: iter.collect() }
}
