//! TRANINC capture destinations and capture content controls.
use crate::state::AppState;
use gpui::App;
use sharex_core::{CaptureOutputPreset as Output, HotkeyType};
use sharex_icons::app as i;
use sharex_ui::flyout::{FlyoutEntry, Toggle};

fn label(en: &'static str, vi: &'static str) -> &'static str {
    if sharex_l10n::language().starts_with("vi") {
        vi
    } else {
        en
    }
}

fn name(output: Output) -> &'static str {
    match output {
        Output::Editor => label("To editor", "Mở trình chỉnh sửa"),
        Output::FileWithDialog => label("To file (Save as...)", "Lưu thành..."),
        Output::Printer => label("To printer", "Gửi đến máy in"),
        Output::PinToScreen => label("Pin to screen", "Ghim lên màn hình"),
        Output::File => label("To file (auto name)", "Lưu tệp tự động"),
        Output::Clipboard => label("To clipboard", "Sao chép vào bộ nhớ tạm"),
        Output::None => label(
            "Custom (ShareX after capture tasks)",
            "Tùy chỉnh tác vụ sau khi chụp",
        ),
    }
}

pub fn tooltip(output: Output) -> String {
    format!("{}: {}", label("Output", "Đầu ra"), name(output))
}

pub fn icon(output: Output) -> &'static str {
    if output == Output::None {
        i::AFTER_CAPTURE_TASKS
    } else {
        crate::menus::after_capture_icon(output.task())
    }
}

fn save(cx: &mut App) {
    AppState::get_mut(cx).save();
    crate::main_window::refresh(cx);
    crate::actions_toolbar::refresh(cx);
}

pub fn content(cx: &App) -> Vec<FlyoutEntry> {
    let c = &AppState::get(cx).config;
    let pointer = FlyoutEntry::item(
        label("Include mouse pointer", "Chụp cả con trỏ chuột"),
        i::POINTER,
        |cx| {
            let task = &mut AppState::get_mut(cx).config.default_task_settings;
            let capture = task.capture_settings.get_or_insert_with(Default::default);
            capture.show_cursor = !capture.show_cursor;
            save(cx);
        },
    )
    .toggle(Toggle::CheckBox(
        c.default_task_settings.capture().show_cursor,
    ));
    vec![
        pointer,
        FlyoutEntry::item(
            label("Stick this toolbar to the image editor header", "Gắn thanh công cụ vào tiêu đề trình chỉnh sửa ảnh"),
            i::TOOLBAR,
            |cx| {
                let c = &mut AppState::get_mut(cx).config;
                c.actions_toolbar_stick_to_editor = !c.actions_toolbar_stick_to_editor;
                crate::actions_toolbar::sync_dock(cx);
                save(cx);
            },
        ).toggle(Toggle::CheckBox(c.actions_toolbar_stick_to_editor)),
        #[cfg(windows)]
        FlyoutEntry::item(
            label(
                "Show this toolbar in captures",
                "Hiện thanh công cụ trong ảnh chụp",
            ),
            i::TOOLBAR,
            |cx| {
                let show = !AppState::get(cx).config.actions_toolbar_show_in_captures;
                if crate::actions_toolbar::set_capture_visibility(show, cx) {
                    AppState::get_mut(cx)
                        .config
                        .actions_toolbar_show_in_captures = show;
                    save(cx);
                }
            },
        )
        .toggle(Toggle::CheckBox(c.actions_toolbar_show_in_captures)),
    ]
}

pub fn menu(cx: &App) -> Vec<FlyoutEntry> {
    let c = &AppState::get(cx).config;
    let current = c.current_output();
    let mut entries = vec![FlyoutEntry::disabled(label("Output", "Đầu ra"), "")];
    for preset in Output::MENU {
        entries.push(
            FlyoutEntry::item(name(preset), icon(preset), move |cx| {
                AppState::get_mut(cx).config.select_output(preset);
                save(cx);
            })
            .toggle(Toggle::Radio(current == preset)),
        );
    }
    if current == Output::None {
        entries.push(FlyoutEntry::disabled(name(current), "").toggle(Toggle::Radio(true)));
    }
    entries.push(FlyoutEntry::Separator);
    for (extra, title) in [
        (
            Output::Clipboard,
            label(
                "Also copy to clipboard",
                "Đồng thời sao chép vào bộ nhớ tạm",
            ),
        ),
        (
            Output::File,
            label("Also save to file (auto name)", "Đồng thời lưu tệp tự động"),
        ),
    ] {
        let checked = c
            .default_task_settings
            .after_capture_job
            .contains(extra.task());
        entries.push(
            FlyoutEntry::item(title, "", move |cx| {
                AppState::get_mut(cx).config.toggle_output_extra(extra);
                save(cx);
            })
            .toggle(Toggle::CheckBox(checked))
            .enabled(current != extra),
        );
    }
    entries.push(FlyoutEntry::Separator);
    entries.extend(content(cx));
    entries.push(FlyoutEntry::Separator);
    entries.push(FlyoutEntry::item(
        label("Open screenshots folder", "Mở thư mục ảnh chụp"),
        i::SCREENSHOTS_FOLDER,
        |cx| {
            crate::jobs::execute_job(HotkeyType::OpenScreenshotsFolder, None, cx);
        },
    ));
    entries.push(FlyoutEntry::item(
        label("More after capture tasks...", "Tác vụ khác sau khi chụp..."),
        i::SLIDERS,
        |cx| {
            crate::task_settings::open_default(cx);
        },
    ));
    entries
}
