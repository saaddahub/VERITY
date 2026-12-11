//! Network controls without a driver (docs/13-network.md): policy-based QoS
//! policies through the NetQos WMI provider, Windows Firewall block rules
//! through `INetFwPolicy2`, and ICMP echo to the default gateway for the
//! network test. Policy and rule names come from the action catalog.

use std::time::{Duration, Instant};

use verity_core::actions::{ActionSys, QosPolicy};
use verity_core::OsError;
use windows::core::{BSTR, PCWSTR};
use windows::Win32::Foundation::{VARIANT_TRUE, WIN32_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetBestRoute, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY, MIB_IPFORWARDROW,
};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NetFwPolicy2, NetFwRule, NET_FW_ACTION_BLOCK, NET_FW_PROFILE2_ALL,
    NET_FW_RULE_DIRECTION, NET_FW_RULE_DIR_IN, NET_FW_RULE_DIR_OUT,
};
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

use crate::actions::WinActionSys;
use crate::wmi::{Com, Value, Wmi};
use crate::{check, from_wide, hresult, wide};

const QOS_NS: &str = r"ROOT\StandardCimv2";
const QOS_CLASS: &str = "MSFT_NetQosPolicySettingData";

fn qos() -> Result<Wmi, OsError> {
    // The persistent store: survives a restart, like a policy made with
    // `New-NetQosPolicy` (its default store).
    Wmi::connect_with(QOS_NS, &[("PolicyStore", "localhost")])
}

/// Names reach WQL and the firewall: Verity's own prefix plus a file name
/// that `ifeo::valid_exe` accepts, so no quote or backslash can appear.
fn checked(name: &str, app: Option<&str>) -> Result<(), OsError> {
    let bad = OsError {
        api: "network rule name",
        code: windows::Win32::Foundation::ERROR_INVALID_PARAMETER.0,
    };
    let exe = name
        .strip_prefix("Verity-")
        .or_else(|| name.strip_prefix("Verity: "))
        .ok_or_else(|| bad.clone())?;
    if !crate::ifeo::valid_exe(exe) || app.is_some_and(|a| a.contains('\0')) {
        return Err(bad);
    }
    Ok(())
}

pub fn qos_policy(name: &str) -> Result<Option<QosPolicy>, OsError> {
    checked(name, None)?;
    let rows = qos()?.query(
        &format!(
            "SELECT AppPathNameMatchCondition, DSCPAction, ThrottleRateAction FROM {QOS_CLASS} WHERE Name = '{name}'"
        ),
        &["AppPathNameMatchCondition", "DSCPAction", "ThrottleRateAction"],
    )?;
    Ok(rows.into_iter().next().map(|r| QosPolicy {
        app: r[0].as_str().unwrap_or_default().to_ascii_lowercase(),
        // -1 means "no DSCP" and 0 throttle means "no limit".
        dscp: match &r[1] {
            Value::Int(d) => u8::try_from(*d).ok(),
            _ => None,
        },
        throttle_bps: r[2].as_u64().filter(|&b| b > 0),
    }))
}

pub fn set_qos_policy(name: &str, p: Option<&QosPolicy>) -> Result<(), OsError> {
    checked(name, p.map(|p| p.app.as_str()))?;
    let w = qos()?;
    match p {
        Some(p) => {
            if !crate::ifeo::valid_exe(&p.app) {
                return checked("", None);
            }
            w.create(
                QOS_CLASS,
                &[
                    ("Name", Value::Text(name.into())),
                    ("AppPathNameMatchCondition", Value::Text(p.app.clone())),
                    (
                        "DSCPAction",
                        p.dscp.map_or(Value::Null, |d| Value::Int(d.into())),
                    ),
                    (
                        "ThrottleRateAction",
                        p.throttle_bps
                            .map_or(Value::Null, |b| Value::Text(b.to_string())),
                    ),
                ],
            )
        }
        None => {
            let rows = w.query(
                &format!("SELECT __RELPATH FROM {QOS_CLASS} WHERE Name = '{name}'"),
                &["__RELPATH"],
            )?;
            for r in rows {
                if let Some(path) = r[0].as_str() {
                    w.delete(path)?;
                }
            }
            Ok(())
        }
    }
}

fn firewall() -> Result<(Com, INetFwPolicy2), OsError> {
    let com = Com::init()?;
    // SAFETY: COM is initialized on this thread for as long as `com` lives.
    let fw: INetFwPolicy2 = unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }
        .map_err(hresult("CoCreateInstance(NetFwPolicy2)"))?;
    Ok((com, fw))
}

const DIRS: [(NET_FW_RULE_DIRECTION, &str); 2] =
    [(NET_FW_RULE_DIR_IN, "in"), (NET_FW_RULE_DIR_OUT, "out")];

/// The rule named `name`, if there is one.
fn rule(fw: &INetFwPolicy2, name: &str) -> Result<Option<INetFwRule>, OsError> {
    // SAFETY: `fw` is live on this COM thread.
    let rules = unsafe { fw.Rules() }.map_err(hresult("INetFwPolicy2::Rules"))?;
    // SAFETY: the BSTR outlives the call; a missing rule is an error result.
    Ok(unsafe { rules.Item(&BSTR::from(name)) }.ok())
}

pub fn fw_block(name: &str) -> Result<Option<String>, OsError> {
    checked(name, None)?;
    let (_com, fw) = firewall()?;
    let mut app = None;
    for (dir, tag) in DIRS {
        let Some(r) = rule(&fw, &format!("{name} ({tag})"))? else {
            return Ok(None);
        };
        // SAFETY: `r` is a live rule object.
        let (action, d, a) = unsafe { (r.Action(), r.Direction(), r.ApplicationName()) };
        let (Ok(action), Ok(d), Ok(a)) = (action, d, a) else {
            return Ok(None);
        };
        if action != NET_FW_ACTION_BLOCK || d != dir {
            return Ok(None);
        }
        app = Some(a.to_string());
    }
    Ok(app)
}

pub fn set_fw_block(name: &str, app: Option<&str>) -> Result<(), OsError> {
    checked(name, app)?;
    let (_com, fw) = firewall()?;
    // SAFETY: `fw` is live on this COM thread.
    let rules = unsafe { fw.Rules() }.map_err(hresult("INetFwPolicy2::Rules"))?;
    for (dir, tag) in DIRS {
        let full = format!("{name} ({tag})");
        match app {
            Some(app) => {
                // SAFETY: COM is initialized; the BSTRs outlive each call.
                unsafe {
                    let r: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)
                        .map_err(hresult("CoCreateInstance(NetFwRule)"))?;
                    r.SetName(&BSTR::from(full.as_str()))
                        .map_err(hresult("INetFwRule::put_Name"))?;
                    r.SetDescription(&BSTR::from("Added by Verity. Undo it in Verity."))
                        .map_err(hresult("INetFwRule::put_Description"))?;
                    r.SetApplicationName(&BSTR::from(app))
                        .map_err(hresult("INetFwRule::put_ApplicationName"))?;
                    r.SetDirection(dir)
                        .map_err(hresult("INetFwRule::put_Direction"))?;
                    r.SetAction(NET_FW_ACTION_BLOCK)
                        .map_err(hresult("INetFwRule::put_Action"))?;
                    r.SetProfiles(NET_FW_PROFILE2_ALL.0)
                        .map_err(hresult("INetFwRule::put_Profiles"))?;
                    r.SetEnabled(VARIANT_TRUE)
                        .map_err(hresult("INetFwRule::put_Enabled"))?;
                    rules.Add(&r).map_err(hresult("INetFwRules::Add"))?;
                }
            }
            None => {
                // Remove takes every rule of that name; loop in case of copies.
                while rule(&fw, &full)?.is_some() {
                    // SAFETY: the BSTR outlives the call.
                    unsafe { rules.Remove(&BSTR::from(full.as_str())) }
                        .map_err(hresult("INetFwRules::Remove"))?;
                }
            }
        }
    }
    Ok(())
}

/// `\Device\HarddiskVolume3\x` to `C:\x`, through the drive letters' targets.
fn dos_path(nt: &str) -> Option<String> {
    for letter in b'A'..=b'Z' {
        let drive = format!("{}:", letter as char);
        let mut buf = vec![0u16; 1024];
        let d = wide(&drive);
        // SAFETY: `d` is NUL-terminated and `buf` is writable.
        let n = unsafe { QueryDosDeviceW(PCWSTR(d.as_ptr()), Some(&mut buf)) } as usize;
        if n == 0 {
            continue;
        }
        let target = from_wide(&buf[..n]);
        if let Some(rest) = nt.strip_prefix(&target) {
            if rest.starts_with('\\') {
                return Some(format!("{drive}{rest}"));
            }
        }
    }
    None
}

/// Full path of a running program by file name, opening no process.
pub fn exe_path(exe: &str) -> Result<Option<String>, OsError> {
    for p in WinActionSys.processes()? {
        if !p.name.eq_ignore_ascii_case(exe) {
            continue;
        }
        if let Some(path) = crate::undocumented::image_path(p.key.pid)?.and_then(|n| dos_path(&n)) {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

/// The IPv4 default gateway, found from the routing table (nothing is sent).
fn gateway() -> Result<Option<u32>, OsError> {
    let mut row = MIB_IPFORWARDROW::default();
    // A public address only picks the default route; no packet goes to it.
    let any = u32::from_ne_bytes([1, 1, 1, 1]);
    // SAFETY: `row` is a valid out-parameter.
    let e = unsafe { GetBestRoute(any, None, &mut row) };
    if e == windows::Win32::Foundation::ERROR_NETWORK_UNREACHABLE.0 {
        return Ok(None);
    }
    check("GetBestRoute", WIN32_ERROR(e))?;
    Ok(Some(row.dwForwardNextHop).filter(|&h| h != 0))
}

/// Round trips to the default gateway in milliseconds, one per `gap`; None
/// for each lost echo. None overall when there is no IPv4 gateway.
/// shortcut: IPv4 only and whole milliseconds (`IcmpSendEcho`); add
/// `Icmp6SendEcho2` when an IPv6-only network shows up.
pub fn gateway_rtts(count: u32, gap: Duration) -> Result<Option<Vec<Option<u32>>>, OsError> {
    let Some(gw) = gateway()? else {
        return Ok(None);
    };
    // SAFETY: no preconditions; closed below.
    let h = unsafe { IcmpCreateFile() }.map_err(hresult("IcmpCreateFile"))?;
    let data = [0x56u8; 32];
    let mut reply = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + data.len() + 8 + 64];
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let start = Instant::now();
        // SAFETY: `data` and `reply` are live buffers of the sizes given.
        let n = unsafe {
            IcmpSendEcho(
                h,
                gw,
                data.as_ptr().cast(),
                data.len() as u16,
                None,
                reply.as_mut_ptr().cast(),
                reply.len() as u32,
                1000,
            )
        };
        out.push(if n > 0 {
            // SAFETY: on success the buffer starts with an ICMP_ECHO_REPLY.
            let r = unsafe { std::ptr::read_unaligned(reply.as_ptr().cast::<ICMP_ECHO_REPLY>()) };
            (r.Status == 0).then_some(r.RoundTripTime)
        } else {
            None
        });
        if let Some(rest) = gap.checked_sub(start.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    // SAFETY: `h` came from IcmpCreateFile and is closed once.
    let _ = unsafe { IcmpCloseHandle(h) };
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_test_binary_path() {
        let me = std::env::current_exe().unwrap();
        let name = me.file_name().unwrap().to_string_lossy().to_string();
        let p = exe_path(&name).unwrap().unwrap();
        assert!(p.eq_ignore_ascii_case(&me.to_string_lossy()), "{p}");
    }

    #[test]
    fn refuses_names_without_verity_prefix_or_with_quotes() {
        assert!(checked("Mine", None).is_err());
        assert!(checked("Verity-a'b.exe", None).is_err());
        assert!(checked(r"Verity: C:\a.exe", None).is_err());
        assert!(checked("Verity-app.exe", None).is_ok());
        assert!(checked("Verity: app.exe", Some(r"C:\a\app.exe")).is_ok());
    }

    #[test]
    fn reads_qos_policies_without_admin() {
        // Reading the store needs no rights; a name Verity never uses is absent.
        assert_eq!(qos_policy("Verity-never-made.exe").unwrap(), None);
    }

    #[test]
    fn reads_firewall_rules_without_admin() {
        assert_eq!(fw_block("Verity: never-made.exe").unwrap(), None);
    }

    /// Run elevated: `cargo test -p verity-sys -- --ignored network`.
    #[test]
    #[ignore = "needs administrator rights"]
    fn network_qos_and_firewall_round_trip() {
        let name = "Verity-verity-selftest.exe";
        let p = QosPolicy {
            app: "verity-selftest.exe".into(),
            dscp: Some(8),
            throttle_bps: Some(8_000_000),
        };
        set_qos_policy(name, Some(&p)).unwrap();
        assert_eq!(qos_policy(name).unwrap(), Some(p));
        set_qos_policy(name, None).unwrap();
        assert_eq!(qos_policy(name).unwrap(), None);

        let rule = "Verity: verity-selftest.exe";
        set_fw_block(rule, Some(r"C:\verity-selftest.exe")).unwrap();
        assert_eq!(
            fw_block(rule).unwrap().as_deref(),
            Some(r"C:\verity-selftest.exe")
        );
        set_fw_block(rule, None).unwrap();
        assert_eq!(fw_block(rule).unwrap(), None);
    }
}
