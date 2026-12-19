#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some((&parser, raw)) = data.split_first() {
        dumbj_vcs::fuzzing::parse_git_output(parser, raw);
    }
});
