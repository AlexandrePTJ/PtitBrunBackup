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

    // Icon and properties of the program in Windows. The icon is made from `icon.svg`.
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        println!("cargo::rerun-if-changed=ui/images/icon.ico");
        winresource::WindowsResource::new()
            .set_icon("ui/images/icon.ico")
            .set("ProductName", "PtitBrunBackup")
            .set("FileDescription", "PtitBrunBackup")
            .compile()
            .expect("the icon must be added to the program");
    }
}
