//! Which antivirus products Windows Security Center knows about, through the
//! documented `IWSCProductList` API (docs/15-malware-scan.md). Read-only.

use verity_core::OsError;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::SecurityCenter::{
    IWSCProductList, WSCProductList, WSC_SECURITY_PRODUCT_STATE_EXPIRED,
    WSC_SECURITY_PRODUCT_STATE_OFF, WSC_SECURITY_PRODUCT_STATE_ON,
    WSC_SECURITY_PRODUCT_STATE_SNOOZED, WSC_SECURITY_PRODUCT_UP_TO_DATE,
    WSC_SECURITY_PROVIDER_ANTIVIRUS,
};

use windows::core::PCWSTR;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::{hresult, wide};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvProduct {
    pub name: String,
    /// "on", "off", "snoozed", "expired" or "unknown".
    pub state: &'static str,
    pub up_to_date: bool,
}

struct Com;

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: balances the successful CoInitializeEx in `antivirus_products`.
        unsafe { CoUninitialize() };
    }
}

/// Every antivirus registered with Security Center, in its order.
pub fn antivirus_products() -> Result<Vec<AvProduct>, OsError> {
    // SAFETY: no preconditions; balanced by `Com`'s Drop (also on S_FALSE).
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .map_err(hresult("CoInitializeEx"))?;
    let _com = Com;
    // SAFETY: COM is initialized on this thread.
    let list: IWSCProductList =
        unsafe { CoCreateInstance(&WSCProductList, None, CLSCTX_INPROC_SERVER) }
            .map_err(hresult("CoCreateInstance(WSCProductList)"))?;
    // SAFETY: `list` is live; Initialize must be called once before Count.
    unsafe { list.Initialize(WSC_SECURITY_PROVIDER_ANTIVIRUS) }
        .map_err(hresult("IWSCProductList::Initialize"))?;
    // SAFETY: `list` is initialized.
    let count = unsafe { list.Count() }.map_err(hresult("IWSCProductList::Count"))?;
    let mut out = Vec::new();
    for i in 0..u32::try_from(count).unwrap_or(0) {
        // SAFETY: `i` is below Count.
        let p = unsafe { list.get_Item(i) }.map_err(hresult("IWSCProductList::get_Item"))?;
        // SAFETY: `p` is a live product for the three reads below.
        let name = unsafe { p.ProductName() }.map_err(hresult("IWscProduct::ProductName"))?;
        let state = unsafe { p.ProductState() }.map_err(hresult("IWscProduct::ProductState"))?;
        let sig =
            unsafe { p.SignatureStatus() }.map_err(hresult("IWscProduct::SignatureStatus"))?;
        out.push(AvProduct {
            name: name.to_string(),
            state: match state {
                WSC_SECURITY_PRODUCT_STATE_ON => "on",
                WSC_SECURITY_PRODUCT_STATE_OFF => "off",
                WSC_SECURITY_PRODUCT_STATE_SNOOZED => "snoozed",
                WSC_SECURITY_PRODUCT_STATE_EXPIRED => "expired",
                _ => "unknown",
            },
            up_to_date: sig == WSC_SECURITY_PRODUCT_UP_TO_DATE,
        });
    }
    Ok(out)
}

/// Opens Windows Security on "Virus & threat protection", which shows
/// Protection history and an "Open app" link for another antivirus. The URI
/// is a constant; nothing a caller sends reaches the shell.
pub fn open_windows_security() -> Result<(), OsError> {
    let verb = wide("open");
    let uri = wide("windowsdefender://threat");
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let r = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(uri.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values up to 32 are error codes (documented for ShellExecute).
    let code = r.0 as usize;
    if code <= 32 {
        return Err(OsError {
            api: "ShellExecuteW",
            code: code as u32,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_antivirus_products() {
        let products = super::antivirus_products().unwrap();
        // Client Windows always registers Defender, on or off.
        assert!(!products.is_empty(), "{products:?}");
        println!("{products:?}");
    }
}
