//! The parsers of git's output, for the fuzz targets. Each takes any bytes and must not
//! panic.

pub fn parse_git_output(parser: u8, raw: &[u8]) {
    match parser % 8 {
        0 => drop(crate::blame::parse_porcelain(raw)),
        1 => drop(crate::status::parse_porcelain_v2(raw)),
        2 => drop(crate::log::parse_log(raw)),
        3 => drop(crate::revision::parse_branches(raw)),
        4 => drop(crate::changes::parse_name_status(raw)),
        5 => drop(crate::changes::parse_ls_tree(raw)),
        6 => drop(crate::tree::parse_tree(raw)),
        _ => drop(crate::tree::parse_batch(raw, raw.len() % 64)),
    }
}
