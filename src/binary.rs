//! Big-endian / little-endian integer helpers and fixed-point conversions.
//! Ported from `app/src/util/binary.h`.

#[inline]
pub fn write_u16_be(buf: &mut [u8], value: u16) {
    buf[..2].copy_from_slice(&value.to_be_bytes());
}

#[inline]
pub fn write_u32_be(buf: &mut [u8], value: u32) {
    buf[..4].copy_from_slice(&value.to_be_bytes());
}

#[inline]
pub fn write_i32_be(buf: &mut [u8], value: i32) {
    buf[..4].copy_from_slice(&value.to_be_bytes());
}

#[inline]
pub fn write_u64_be(buf: &mut [u8], value: u64) {
    buf[..8].copy_from_slice(&value.to_be_bytes());
}

#[inline]
pub fn read_u16_be(buf: &[u8]) -> u16 {
    u16::from_be_bytes([buf[0], buf[1]])
}

#[inline]
pub fn read_u32_be(buf: &[u8]) -> u32 {
    u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]])
}

#[inline]
pub fn read_u64_be(buf: &[u8]) -> u64 {
    u64::from_be_bytes([
        buf[0], buf[1], buf[2], buf[3], buf[4], buf[5], buf[6], buf[7],
    ])
}

/// Convert a float in `[0.0, 1.0]` to an unsigned 16-bit fixed-point value.
#[inline]
pub fn float_to_u16fp(f: f32) -> u16 {
    let clamped = f.clamp(0.0, 1.0);
    let u = (clamped * 65536.0) as u32;
    if u > 0xFFFF {
        0xFFFF
    } else {
        u as u16
    }
}

/// Convert a float in `[-1.0, 1.0]` to a signed 16-bit fixed-point value.
#[inline]
pub fn float_to_i16fp(f: f32) -> i16 {
    let clamped = f.clamp(-1.0, 1.0);
    let i = (clamped * 32768.0) as i32;
    if i > 0x7FFF {
        0x7FFF
    } else if i < -0x8000 {
        -0x8000
    } else {
        i as i16
    }
}
