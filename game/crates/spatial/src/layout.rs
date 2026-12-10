//! The distance walk's call and image layout, checked against the C adapter in the stand-in host's tests.

pub(crate) const RESULT_X: usize = 0;

#[cfg(test)]
pub(crate) const ADAPTER: [u64; 10] = [
    0x83f1_0410, // metric table
    0x83e6_0c8c, // first height scale
    0x83e6_07c0, // second height scale
    0x84e8_c938, // region cell
    0x84c9_f6c0, // origin cell
    0x84eb_6888, // world cell
    0,           // walker
    1,           // other actor
    RESULT_X as u64,
    4, // gate decline
];
