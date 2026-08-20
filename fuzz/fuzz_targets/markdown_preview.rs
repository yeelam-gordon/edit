#![no_main]

use edit::markdown;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let source = String::from_utf8_lossy(data);
    let blocks = markdown::parse(&source);
    let width = data.first().map_or(80, |byte| isize::from(*byte).max(1));
    let _ = markdown::render(&blocks, width);
});
