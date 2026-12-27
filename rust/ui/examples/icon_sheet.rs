//! Tray icons with the same values and places as `HotCPU.RustCompare icons`, five times as large.
//! Usage: icon_sheet <file.png>

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use hotcpu_core::settings::Settings;
    use hotcpu_core::theme::Color;
    use hotcpu_core::tray::Face;
    use hotcpu_ui::canvas::Rect;
    use hotcpu_ui::picture::Picture;
    use hotcpu_ui::tray_icon;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    const ZOOM: usize = 5;
    const CELL: usize = 34 * ZOOM;

    // SAFETY: nothing else has started COM on this thread.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let file = std::env::args().nth(1).expect("icon_sheet <file.png>");
    let (green, white) = (Color::rgb(0, 200, 120), Color::WHITE);
    let text = |text: &str, color, is_speed| Face::Text { text: text.into(), color, is_speed };
    let faces = [
        text("5", green, false),
        text("57", green, false),
        text("100", green, false),
        text("1.9k", white, false),
        text("--", white, false),
        text("40K", white, true),
        text("↑.4M", white, true),
        text("250\nM", white, true),
        Face::Pepper(green),
        Face::Pepper(Color::rgb(255, 60, 40)),
        Face::Warning,
    ];
    let bold = Settings { tray_font_style: 1, font_size: 11, ..Settings::default() };
    let rows = [(16, Settings::default()), (20, Settings::default()), (24, bold), (32, Settings::default())];
    let sheet = Picture::new((faces.len() * CELL) as u32, (rows.len() * CELL) as u32)?;
    let mut icons = Vec::new();
    for (row, (size, settings)) in rows.iter().enumerate() {
        for (column, face) in faces.iter().enumerate() {
            icons.push((column * CELL, row * CELL, tray_icon::draw(face, *size, settings)?));
        }
    }
    let back = 40u32;
    sheet.canvas.paint(|c| {
        c.clear(Color::rgb(back as u8, back as u8, back as u8));
        for (left, top, icon) in &icons {
            for (i, pixel) in icon.data.as_chunks::<4>().0.iter().enumerate() {
                let over = |value: u8| (u32::from(value) + back * (255 - u32::from(pixel[3])) / 255).min(255) as u8;
                let (x, y) = (left + i % icon.width * ZOOM, top + i / icon.width * ZOOM);
                let color = Color::rgb(over(pixel[2]), over(pixel[1]), over(pixel[0]));
                c.fill(Rect::new(x as f32, y as f32, ZOOM as f32, ZOOM as f32), 0.0, color);
            }
        }
    })?;
    sheet.save_png(file.as_ref())
}

#[cfg(not(windows))]
fn main() {}
