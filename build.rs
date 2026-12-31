use slint_build::{CompilerConfiguration, DefaultTranslationContext};

fn main() {
    // Lets the tests find the elements of the windows.
    let is_debug = std::env::var("PROFILE").is_ok_and(|profile| profile == "debug");
    let config = CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_debug_info(is_debug)
        .with_bundled_translations("translations")
        .with_default_translation_context(DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("the interface must compile");
}
