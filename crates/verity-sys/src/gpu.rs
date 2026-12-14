//! Hardware-accelerated GPU scheduling support per graphics adapter, from the
//! documented kernel thunks `D3DKMTEnumAdapters2` and `D3DKMTQueryAdapterInfo`
//! (`KMTQAITYPE_WDDM_2_7_CAPS`).

use verity_core::OsError;
use windows::Wdk::Graphics::Direct3D::{
    D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTERINFO,
    D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO, D3DKMT_WDDM_2_7_CAPS,
    KMTQAITYPE_WDDM_2_7_CAPS,
};
use windows::Win32::Foundation::NTSTATUS;

/// What one adapter's driver reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HagsCaps {
    pub supported: bool,
    pub enabled: bool,
    pub enabled_by_default: bool,
}

fn nt(api: &'static str, s: NTSTATUS) -> Result<(), OsError> {
    if s.is_ok() {
        Ok(())
    } else {
        Err(OsError {
            api,
            code: s.0 as u32,
        })
    }
}

/// One entry per adapter whose driver answers the WDDM 2.7 query; drivers
/// older than WDDM 2.7 are left out.
pub fn hags() -> Result<Vec<HagsCaps>, OsError> {
    let mut e = D3DKMT_ENUMADAPTERS2::default();
    // SAFETY: a null adapter array asks only for the count.
    nt("D3DKMTEnumAdapters2", unsafe {
        D3DKMTEnumAdapters2(&mut e)
    })?;
    let mut list = vec![D3DKMT_ADAPTERINFO::default(); e.NumAdapters as usize];
    e.pAdapters = list.as_mut_ptr();
    // SAFETY: `list` holds NumAdapters entries and outlives the call.
    nt("D3DKMTEnumAdapters2", unsafe {
        D3DKMTEnumAdapters2(&mut e)
    })?;
    list.truncate(e.NumAdapters as usize);
    let mut out = Vec::new();
    for a in &list {
        let mut caps = D3DKMT_WDDM_2_7_CAPS::default();
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: a.hAdapter,
            Type: KMTQAITYPE_WDDM_2_7_CAPS,
            pPrivateDriverData: (&mut caps as *mut D3DKMT_WDDM_2_7_CAPS).cast(),
            PrivateDriverDataSize: std::mem::size_of::<D3DKMT_WDDM_2_7_CAPS>() as u32,
        };
        // SAFETY: `q` points at `caps`, sized as the query type requires.
        let ok = unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok();
        // SAFETY: the handle came from D3DKMTEnumAdapters2 and is closed once.
        let _ = unsafe {
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
                hAdapter: a.hAdapter,
            })
        };
        if !ok {
            continue;
        }
        // SAFETY: every bit pattern of the union is a valid u32.
        let bits = unsafe { caps.Anonymous.Value };
        out.push(HagsCaps {
            supported: bits & 1 != 0,
            enabled: bits & 2 != 0,
            enabled_by_default: bits & 4 != 0,
        });
    }
    Ok(out)
}
