//! The city's shaders parse and validate, so a typo fails here rather than
//! when the 3D view first opens.

fn validate(name: &str, source: &str) {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default(),
    )
    .validate(&module)
    .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(source)));
}

#[test]
fn the_city_shader_is_valid() {
    validate(
        "city.wgsl",
        concat!(
            include_str!("../src/frame.wgsl"),
            include_str!("../src/city.wgsl")
        ),
    );
}

#[test]
fn the_post_shader_is_valid() {
    validate("post.wgsl", include_str!("../src/post.wgsl"));
}

#[test]
fn the_ambient_occlusion_shader_is_valid() {
    validate(
        "ssao.wgsl",
        concat!(
            include_str!("../src/frame.wgsl"),
            include_str!("../src/ssao.wgsl")
        ),
    );
}
