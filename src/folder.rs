use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};
use windows::{
    core::{w, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::{
            Shell::{
                Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog, IShellItem,
                SHCreateItemFromParsingName, FOS_DONTADDTORECENT, FOS_FILEMUSTEXIST,
                FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
                FOS_PICKFOLDERS, FOS_STRICTFILETYPES, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
        },
    },
};

#[derive(Clone, Copy)]
pub enum Kind {
    Dialogue,
    Preset,
}

impl Kind {
    fn extension(self) -> &'static str {
        match self {
            Self::Dialogue => "vvread",
            Self::Preset => "vvtune",
        }
    }
}

/// Run on a dedicated thread so the reader keeps processing window messages.
pub fn choose(initial: Option<&Path>) -> Result<Option<PathBuf>, String> {
    select(None, false, initial, None)
}

/// The optional default name is a filename stem. The native dialog adds
/// the extension before asking whether to overwrite the selected file.
pub fn file(
    kind: Kind,
    save: bool,
    initial: Option<&Path>,
    name: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    select(Some(kind), save, initial, name)
}

fn select(
    kind: Option<Kind>,
    save: bool,
    initial: Option<&Path>,
    name: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    match show_dialog(kind, save, initial, name) {
        Ok(path) => {
            if let Some(kind) = kind {
                // Do not alter the chosen path after the overwrite prompt.
                let ext = kind.extension();
                if !path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case(OsStr::new(ext)))
                {
                    return Err(format!(".{ext} 확장자의 파일을 선택해 주세요."));
                }
                if !save && !path.is_file() {
                    return Err("선택한 파일을 찾을 수 없습니다.".into());
                }
            }
            Ok(Some(path))
        }
        Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => Ok(None),
        Err(e) if kind.is_some() => Err(format!("파일을 선택할 수 없습니다. {e}")),
        Err(e) => Err(format!("저장 폴더를 선택할 수 없습니다. {e}")),
    }
}

fn show_dialog(
    kind: Option<Kind>,
    save: bool,
    initial: Option<&Path>,
    name: Option<&str>,
) -> windows::core::Result<PathBuf> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }

    // All COM handles are local to this thread and drop before the apartment.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let class = if save { FileSaveDialog } else { FileOpenDialog };
        let dialog: IFileDialog = CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?;
        let options = match kind {
            None => FOS_PICKFOLDERS,
            Some(_) if save => FOS_OVERWRITEPROMPT | FOS_STRICTFILETYPES,
            Some(_) => FOS_FILEMUSTEXIST,
        };
        dialog.SetOptions(
            dialog.GetOptions()?
                | options
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )?;
        if let Some(kind) = kind {
            let (description, pattern, open_title, save_title, default_stem) = match kind {
                Kind::Dialogue => (
                    w!("대화 파일 (*.vvread)"),
                    w!("*.vvread"),
                    w!("대화 열기"),
                    w!("대화 저장"),
                    "새 대화",
                ),
                Kind::Preset => (
                    w!("음성 설정 파일 (*.vvtune)"),
                    w!("*.vvtune"),
                    w!("음성 설정 불러오기"),
                    w!("음성 설정 저장"),
                    "음성 설정",
                ),
            };
            dialog.SetTitle(if save { save_title } else { open_title })?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: description,
                pszSpec: pattern,
            }])?;
            dialog.SetDefaultExtension(&HSTRING::from(kind.extension()))?;
            if save || name.is_some() {
                let stem = name
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(default_stem);
                dialog.SetFileName(&HSTRING::from(format!("{stem}.{}", kind.extension())))?;
            }
        } else {
            dialog.SetTitle(w!("WAV 파일을 저장할 폴더 선택"))?;
            dialog.SetOkButtonLabel(w!("여기에 저장"))?;
        }
        if let Some(path) = initial {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let item: windows::core::Result<IShellItem> =
                SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None);
            if let Ok(item) = item {
                // A previously selected folder may have disappeared.
                let _ = dialog.SetFolder(&item);
            }
        }

        // Never make another application's window the modal owner.
        let foreground = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(foreground, Some(&mut pid));
        let owner = if pid == std::process::id() {
            foreground
        } else {
            HWND::default()
        };
        dialog.Show(owner)?;
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(PathBuf::from(value))
    }
}
