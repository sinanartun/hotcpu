//! Shows the small windows, one after the other: `dialogs [theme] [language]`.

#[cfg(windows)]
fn main() {
    use std::cell::RefCell;
    use std::rc::Rc;

    use hotcpu_core::texts::Texts;
    use hotcpu_core::theme::Theme;
    use hotcpu_ui::dialog::{self, Block, Content, Dialog, Event, Options};
    use windows::Win32::UI::WindowsAndMessaging::*;

    let mut args = std::env::args().skip(1);
    let theme = Theme::find(&args.next().unwrap_or("Dark".into()), false);
    let texts = Texts::for_setting(Some(&args.next().unwrap_or("en-US".into())), "en-US");
    let text = |key: &str| texts.get(key).to_owned();
    let button = |key: &str| Some(texts.get(key).to_owned());
    let setup = |blocks: Vec<Block>, accept, close| Content { title: text("Setup_Title"), blocks, accept, close };
    let heading = |key: &str| Block::Heading(text(key));
    let link = |key: &str| Block::Link(text(key));
    let contents = [
        setup(
            vec![
                heading("Setup_Title"),
                Block::Text(text("Setup_Offer"), theme.text),
                Block::Text(text("Setup_Steps") + "\n\n" + texts.get("Setup_Approval"), theme.dim_text),
                Block::Text(text("Setup_Refused"), theme.warning),
                link("Setup_ManualLink"),
            ],
            button("Setup_Install"),
            button("Setup_NotNow"),
        ),
        setup(vec![heading("Tray_Menu_DownloadingPawnIo"), Block::Progress(Some(0.4))], None, button("Common_Cancel")),
        setup(vec![heading("Tray_Menu_InstallingPawnIo"), Block::Progress(None)], None, None),
        Content {
            title: "HotCPU".into(),
            blocks: vec![
                heading("ErrorReport_Title"),
                Block::Text(text("ErrorReport_Text"), theme.text),
                link("ErrorReport_Details"),
            ],
            accept: button("ErrorReport_Allow"),
            close: button("ErrorReport_Decline"),
        },
    ];

    for content in contents {
        let has_buttons = content.close.is_some();
        let options = Options {
            theme,
            is_right_to_left: texts.is_right_to_left(),
            width: 420,
            is_notice: false,
            enter_accepts: true,
        };
        let shown: Rc<RefCell<Option<Dialog>>> = Rc::default();
        let closing = Rc::clone(&shown);
        let on_event = move |event| {
            println!("{event:?}");
            if event != Event::Link {
                drop(closing.take());
                // SAFETY: ends the loop below.
                unsafe { PostQuitMessage(0) };
            }
        };
        *shown.borrow_mut() = Some(Dialog::open(options, content, on_event).expect("a window"));
        let mut message = MSG::default();
        // SAFETY: an ordinary message loop; the timer ends the window without buttons.
        unsafe {
            // Windows has timers without a window too, so its number counts.
            let end = if has_buttons { None } else { Some(SetTimer(None, 0, 4000, None)) };
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if message.message == WM_TIMER && Some(message.wParam.0) == end {
                    break;
                }
                if !dialog::handles(&message) {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn main() {}
