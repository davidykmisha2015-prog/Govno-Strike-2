fn main() {
    println!("cargo:rerun-if-changed=resources/GameLogo.png");

    #[cfg(target_os = "windows")]
    embed_windows_icon();
}

#[cfg(target_os = "windows")]
fn embed_windows_icon() {
    use std::path::PathBuf;

    let out_dir = match std::env::var("OUT_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return,
    };
    let ico_path = out_dir.join("game_icon.ico");

    // Конвертуємо resources/GameLogo.png -> 256x256 .ico для іконки .exe у Провіднику Windows
    if let Ok(img) = image::open("resources/GameLogo.png") {
        let resized = img.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
        if resized.save_with_format(&ico_path, image::ImageFormat::Ico).is_ok() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon(ico_path.to_string_lossy().as_ref());
            res.set("ProductName", "Govno-Strike 2");
            res.set("FileDescription", "Govno-Strike 2");
            if let Err(err) = res.compile() {
                println!("cargo:warning=Failed to compile Windows icon resource: {}", err);
            }
        }
    }
}
