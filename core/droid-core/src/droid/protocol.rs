//! The bytes a Droid Depot droid understands. Constants come from the public pyDroidDepot
//! project and from watching the droid answer.

use uuid::Uuid;

pub const SERVICE: Uuid = Uuid::from_u128(0x09b600a0_3e42_41fc_b474_e9c0c8f0c801);
/// The droid's messages to us arrive here.
pub const NOTIFY: Uuid = Uuid::from_u128(0x09b600b0_3e42_41fc_b474_e9c0c8f0c801);
/// Commands are written here.
pub const COMMAND: Uuid = Uuid::from_u128(0x09b600b1_3e42_41fc_b474_e9c0c8f0c801);
/// Disney's Bluetooth manufacturer id, as it appears in the droid's advertisement.
pub const DISNEY_MANUFACTURER: u16 = 0x0183;
/// The name every droid advertises.
pub const DROID_NAME: &str = "DROID";

/// Sent twice after connecting; the droid answers with its firmware and personality.
pub const HANDSHAKE: [u8; 3] = [0x22, 0x20, 0x01];

pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// Frame a droid command: `[len|0x20, flag, id, 0x40+len, payload...]`. `flag` defaults to
/// 0x42 for the multipurpose command (0x0f) and 0x00 otherwise.
pub fn frame(command: u8, payload: &[u8], flag: Option<u8>) -> Vec<u8> {
    let n = payload.len() as u8;
    let mut out = vec![(n + 3) | 0x20, flag.unwrap_or(if command == 0x0f { 0x42 } else { 0x00 }), command, 0x40 + n];
    out.extend_from_slice(payload);
    out
}

/// Multipurpose (0x0f) audio-controller command: 0x0e volume, 0x1f sound bank, 0x18 play track.
pub fn audio(audio_command: u8, value: u8) -> Vec<u8> {
    frame(0x0f, &[0x44, 0x00, audio_command, value], None)
}
pub const AUDIO_VOLUME: u8 = 0x0e;
pub const AUDIO_BANK: u8 = 0x1f;
pub const AUDIO_PLAY: u8 = 0x18;

/// The droid turns its head back to the middle.
pub fn center_head(speed: u8) -> Vec<u8> {
    frame(0x0f, &[0x44, 0x01, speed, 0], None)
}

/// Keeps the link alive while nothing else is sent.
pub fn heartbeat() -> Vec<u8> {
    frame(0x0e, &[], None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motor { Left = 0, Right = 1, Head = 2 }

/// For the head, forward is left and backward is right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spin { Forward = 0, Backward = 8 }

/// SetMotorSpeed (0x05): `[dir<<4 | motor, speed, ramp hi, ramp lo, delay hi, delay lo]`.
pub fn motor(motor: Motor, spin: Spin, speed: u8, flag: u8) -> Vec<u8> {
    const RAMP: u16 = 300;
    frame(0x05, &[(spin as u8) << 4 | motor as u8, speed, (RAMP >> 8) as u8, (RAMP & 0xff) as u8, 0, 0], Some(flag))
}

/// The motor commands behind each drive key: w s a d wheels, q e head.
pub fn spins(key: char) -> Vec<(Motor, Spin, &'static str)> {
    match key {
        'w' => vec![(Motor::Left, Spin::Forward, "left fwd"), (Motor::Right, Spin::Forward, "right fwd")],
        's' => vec![(Motor::Left, Spin::Backward, "left back"), (Motor::Right, Spin::Backward, "right back")],
        'a' => vec![(Motor::Left, Spin::Backward, "left back"), (Motor::Right, Spin::Forward, "right fwd")],
        'd' => vec![(Motor::Left, Spin::Forward, "left fwd"), (Motor::Right, Spin::Backward, "right back")],
        'q' => vec![(Motor::Head, Spin::Forward, "head left")],
        'e' => vec![(Motor::Head, Spin::Backward, "head right")],
        _ => vec![],
    }
}

pub fn is_head(key: char) -> bool { key == 'q' || key == 'e' }

/// Firmware info (0x81), the droid's answer to the handshake: byte 5 carries the
/// affiliation as 0x80 + 2 * id, byte 6 the personality id.
pub fn personality(message: &[u8]) -> Option<(i32, i32)> {
    (message.len() >= 7 && message[2] == 0x81).then(|| (message[6] as i32, (message[5] as i32 - 0x80) / 2))
}
