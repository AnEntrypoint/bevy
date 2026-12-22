pub fn of(image: &[u8], rules: &[u8]) -> String {
    let sum = image.iter().chain(rules).fold(0xcbf2_9ce4_8422_2325_u64, |sum, &byte| (sum ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{sum:016x}")
}
