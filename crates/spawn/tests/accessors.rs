const WORDS: &str = include_str!("accessors.wgsl");

#[test]
fn every_accessor_the_page_makes_is_sound_wgsl() {
    let module = naga::front::wgsl::parse_str(WORDS).unwrap_or_else(|error| panic!("{}", error.emit_to_string(WORDS)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|error| panic!("{}", error.emit_to_string(WORDS)));
    assert!(module.functions.len() > 50);
}
