#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (String, Vec<(u32, u32)>)| {
    let (text, positions) = input;
    if let Err(error) = dumbj_lsp::fuzzing::convert_positions(&text, &positions) {
        panic!("{error}");
    }
});
