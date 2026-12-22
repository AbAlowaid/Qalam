//! Native file dialogs and shell actions.
use std::path::{Path, PathBuf};
use windows::{
    core::{Interface, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        System::Com::*,
        UI::{
            Shell::{Common::COMDLG_FILTERSPEC, *},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};
fn path(i: &IShellItem) -> Result<PathBuf> {
    unsafe {
        let p = i.GetDisplayName(SIGDN_FILESYSPATH)?;
        let s = PathBuf::from(
            <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(p.as_wide()),
        );
        CoTaskMemFree(Some(p.0 as _));
        Ok(s)
    }
}
struct Filters {
    keep: Vec<(HSTRING, HSTRING)>,
}
impl Filters {
    fn new(list: &[(String, Vec<String>)]) -> Self {
        Filters {
            keep: list
                .iter()
                .map(|(n, e)| {
                    let p = e
                        .iter()
                        .map(|e| format!("*.{e}"))
                        .collect::<Vec<_>>()
                        .join(";");
                    (n.as_str().into(), p.as_str().into())
                })
                .collect(),
        }
    }
    fn specs(&self) -> Vec<COMDLG_FILTERSPEC> {
        self.keep
            .iter()
            .map(|(n, p)| COMDLG_FILTERSPEC {
                pszName: PCWSTR(n.as_ptr()),
                pszSpec: PCWSTR(p.as_ptr()),
            })
            .collect()
    }
}
fn start_in(d: &IFileDialog, dir: Option<&Path>) {
    if let Some(p) = dir {
        unsafe {
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                &HSTRING::from(p),
                None::<&IBindCtx>,
            ) {
                let _ = d.SetFolder(&i);
            }
        }
    }
}
/// `filters` are (label, extensions). Returns nothing when canceled.
pub fn open(
    owner: HWND,
    title: &str,
    filters: &[(String, Vec<String>)],
    many: bool,
    dir: Option<&Path>,
) -> Vec<PathBuf> {
    (|| -> Result<Vec<PathBuf>> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let f = Filters::new(filters);
            d.SetFileTypes(&f.specs())?;
            d.SetTitle(&HSTRING::from(title))?;
            let mut o = d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_NOCHANGEDIR;
            if many {
                o |= FOS_ALLOWMULTISELECT
            }
            d.SetOptions(o)?;
            start_in(&d.cast()?, dir);
            d.Show(Some(owner))?;
            let r = d.GetResults()?;
            (0..r.GetCount()?).map(|i| path(&r.GetItemAt(i)?)).collect()
        }
    })()
    .unwrap_or_default()
}
/// Save dialog with overwrite confirmation. `filters` are (label, extension). Returns the path and chosen filter.
pub fn save(
    owner: HWND,
    title: &str,
    name: &str,
    filters: &[(String, String)],
    sel: usize,
    dir: Option<&Path>,
) -> Option<(PathBuf, usize)> {
    (|| -> Result<(PathBuf, usize)> {
        unsafe {
            let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            let f = Filters::new(
                &filters
                    .iter()
                    .map(|(n, e)| (n.clone(), vec![e.clone()]))
                    .collect::<Vec<_>>(),
            );
            d.SetFileTypes(&f.specs())?;
            d.SetFileTypeIndex(sel as u32 + 1)?;
            d.SetDefaultExtension(&HSTRING::from(filters[sel].1.as_str()))?;
            d.SetTitle(&HSTRING::from(title))?;
            d.SetFileName(&HSTRING::from(name))?;
            d.SetOptions(
                d.GetOptions()?
                    | FOS_FORCEFILESYSTEM
                    | FOS_OVERWRITEPROMPT
                    | FOS_NOCHANGEDIR
                    | FOS_STRICTFILETYPES,
            )?;
            start_in(&d.cast()?, dir);
            d.Show(Some(owner))?;
            Ok((
                path(&d.GetResult()?)?,
                (d.GetFileTypeIndex()? as usize)
                    .saturating_sub(1)
                    .min(filters.len() - 1),
            ))
        }
    })()
    .ok()
}
pub fn folder(owner: HWND, title: &str) -> Option<PathBuf> {
    (|| -> Result<PathBuf> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            d.SetTitle(&HSTRING::from(title))?;
            d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_PICKFOLDERS)?;
            d.Show(Some(owner))?;
            path(&d.GetResult()?)
        }
    })()
    .ok()
}
/// Shows a file selected in File Explorer.
pub fn reveal(p: &Path) -> bool {
    unsafe {
        let id = ILCreateFromPathW(&HSTRING::from(p));
        if id.is_null() {
            return false;
        }
        let r = SHOpenFolderAndSelectItems(id, None, 0).is_ok();
        ILFree(Some(id));
        r
    }
}
/// Opens an http, https or mailto address, or an ms-settings page, with the system handler.
pub fn open_link(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    if !["http://", "https://", "mailto:", "ms-settings:"]
        .iter()
        .any(|p| l.starts_with(p))
        || url.chars().any(|c| c.is_control())
    {
        return false;
    }
    unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &HSTRING::from(url),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as usize
            > 32
    }
}
