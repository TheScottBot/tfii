//! Any bytes given to the decoder either are refused or decode to a message
//! that encodes, and decoding that encoding gives the same message again.

#![no_main]

use tfii_protocol::codec::{decode_line, encode_line};

libfuzzer_sys::fuzz_target!(|line: &[u8]| {
    let Ok(decoded) = decode_line(line) else { return };
    let encoded = encode_line(&decoded).expect("a decoded message encodes within the limit");
    let (_, without_line_break) = encoded.split_last().expect("an encoding is not empty");
    let decoded_again = decode_line(without_line_break).expect("an encoding decodes");
    let encoded_again = encode_line(&decoded_again).expect("and encodes again");
    assert_eq!(encoded_again, encoded);
});
