//! TRANINC actions toolbar output selection, shared with the after-capture task list.
use super::ApplicationConfig;
use crate::{AfterCaptureTasks as Task, CaptureOutputPreset as Output};

impl Output {
    /// Detection priority follows the C# menu, not the persisted enum order.
    pub const MENU: [Self; 6] = [
        Self::Editor,
        Self::FileWithDialog,
        Self::Printer,
        Self::PinToScreen,
        Self::File,
        Self::Clipboard,
    ];

    pub fn task(self) -> Task {
        match self {
            Self::Editor => Task::AnnotateImage,
            Self::FileWithDialog => Task::SaveImageToFileWithDialog,
            Self::Printer => Task::SendImageToPrinter,
            Self::PinToScreen => Task::PinToScreen,
            Self::File => Task::SaveImageToFile,
            Self::Clipboard => Task::CopyImageToClipboard,
            Self::None => Task::None,
        }
    }
}

impl ApplicationConfig {
    pub fn current_output(&self) -> Output {
        let job = self.default_task_settings.after_capture_job;
        let preferred = self.actions_toolbar_output_preset;
        if preferred != Output::None && job.contains(preferred.task()) {
            return preferred;
        }
        Output::MENU
            .into_iter()
            .find(|p| job.contains(p.task()))
            .unwrap_or_default()
    }

    pub fn select_output(&mut self, next: Output) {
        if next == Output::None {
            return;
        }
        let current = self.current_output();
        let job = &mut self.default_task_settings.after_capture_job;
        for preset in Output::MENU {
            // Copy and save survive a switch only when they were extras.
            let extra = matches!(preset, Output::Clipboard | Output::File)
                && preset != current
                && job.contains(preset.task());
            job.set(preset.task(), preset == next || extra);
        }
        self.actions_toolbar_output_preset = next;
    }

    pub fn toggle_output_extra(&mut self, extra: Output) {
        if matches!(extra, Output::Clipboard | Output::File) && extra != self.current_output() {
            self.default_task_settings
                .after_capture_job
                .toggle(extra.task());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_switch_preserves_extras_and_unrelated_tasks() {
        let mut c = ApplicationConfig::default();
        c.default_task_settings.after_capture_job |= Task::AddImageEffects;
        assert_eq!(c.current_output(), Output::Editor);
        c.select_output(Output::Clipboard);
        c.toggle_output_extra(Output::Clipboard);
        let saved = serde_json::to_string(&c).unwrap();
        let mut c: ApplicationConfig = serde_json::from_str(&saved).unwrap();
        assert_eq!(c.current_output(), Output::Clipboard);
        assert!(
            c.default_task_settings
                .after_capture_job
                .contains(Task::SaveImageToFile)
        );
        c.select_output(Output::Printer);
        assert_eq!(
            c.default_task_settings.after_capture_job,
            Task::AddImageEffects | Task::SendImageToPrinter | Task::SaveImageToFile
        );
        c.toggle_output_extra(Output::File);
        assert_eq!(
            c.default_task_settings.after_capture_job,
            Task::AddImageEffects | Task::SendImageToPrinter
        );
    }

    #[test]
    fn manual_changes_override_stale_preference() {
        let mut c = ApplicationConfig::default();
        c.select_output(Output::PinToScreen);
        c.default_task_settings.after_capture_job =
            Task::SaveImageToFileWithDialog | Task::CopyImageToClipboard;
        assert_eq!(c.current_output(), Output::FileWithDialog);
        c.default_task_settings.after_capture_job = Task::None;
        assert_eq!(c.current_output(), Output::None);
        for output in Output::MENU {
            c.select_output(output);
            assert_eq!(c.default_task_settings.after_capture_job, output.task());
        }
    }
}
