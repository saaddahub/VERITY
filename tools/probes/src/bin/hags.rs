//! Prints hardware-accelerated GPU scheduling support per adapter and the
//! HwSchMode registry value (`gpu.hags_toggle`).
fn main() {
    match verity_sys::gpu::hags() {
        Ok(v) => {
            for (i, c) in v.iter().enumerate() {
                println!("adapter {i}: {c:?}");
            }
            if v.is_empty() {
                println!("no adapter answered the WDDM 2.7 query");
            }
        }
        Err(e) => println!("query failed: {e}"),
    }
}
