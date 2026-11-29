pub fn get_system_accent_color() -> Option<u32> {
    #[cfg(target_os = "windows")]
    {
        windows_accent()
    }
    #[cfg(target_os = "macos")]
    {
        macos_accent()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
fn windows_accent() -> Option<u32> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};

    let settings = UISettings::new().ok()?;
    let color = settings.GetColorValue(UIColorType::Accent).ok()?;
    Some(((color.R as u32) << 16) | ((color.G as u32) << 8) | (color.B as u32))
}

#[cfg(target_os = "macos")]
fn macos_accent() -> Option<u32> {
    use objc2_app_kit::{NSColor, NSColorSpace};

    unsafe {
        let accent = NSColor::controlAccentColor();
        let srgb = NSColorSpace::sRGBColorSpace();
        let converted = accent.colorUsingColorSpace(&srgb);

        let r = (*converted?.redComponent() * 255.0).round() as u32;
        let g = (*converted?.greenComponent() * 255.0).round() as u32;
        let b = (converted?.blueComponent() * 255.0).round() as u32;

        Some((r << 16) | (g << 8) | b)
    }
}