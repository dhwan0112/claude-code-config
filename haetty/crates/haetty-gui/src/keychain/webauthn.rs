use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::core::{GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::{HMODULE, HWND};
use windows_sys::Win32::Networking::WindowsWebServices::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

use super::auth::{AuthError, Authenticator, Cancel};
use super::Secret;

const RP_ID: &str = "keychain.haetty.invalid";
const RP_NAME: &str = "haetty keychain";
const USER_NAME: &str = "haetty keychain";
const USER_ID: &[u8] = b"haetty-keychain";
const CHALLENGE: &str = "aGFldHR5LWtleWNoYWlu";
const TIMEOUT_MS: u32 = 60_000;
const SALT_LEN: u32 = 32;
const BUSY: i32 = 0x800706FFu32 as i32;
const CANCELLED: i32 = 0x800704C7u32 as i32;
const USER_CANCELLED: i32 = 0x80090036u32 as i32;
const BUSY_WAIT: Duration = Duration::from_secs(3);
const LIBRARY: &str = "webauthn.dll";
const ABSENT: &str = "this Windows has no WebAuthn";

pub struct WebAuthn;

struct Api {
    version: unsafe extern "system" fn() -> u32,
    cancellation_id: unsafe extern "system" fn(*mut GUID) -> HRESULT,
    cancel: unsafe extern "system" fn(*const GUID) -> HRESULT,
    error_name: unsafe extern "system" fn(HRESULT) -> PCWSTR,
    make: unsafe extern "system" fn(
        HWND,
        *const WEBAUTHN_RP_ENTITY_INFORMATION,
        *const WEBAUTHN_USER_ENTITY_INFORMATION,
        *const WEBAUTHN_COSE_CREDENTIAL_PARAMETERS,
        *const WEBAUTHN_CLIENT_DATA,
        *const WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS,
        *mut *mut WEBAUTHN_CREDENTIAL_ATTESTATION,
    ) -> HRESULT,
    free_attestation: unsafe extern "system" fn(*const WEBAUTHN_CREDENTIAL_ATTESTATION),
    assertion: unsafe extern "system" fn(
        HWND,
        PCWSTR,
        *const WEBAUTHN_CLIENT_DATA,
        *const WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS,
        *mut *mut WEBAUTHN_ASSERTION,
    ) -> HRESULT,
    free_assertion: unsafe extern "system" fn(*const WEBAUTHN_ASSERTION),
}

unsafe fn entry<F: Copy>(module: HMODULE, name: &[u8]) -> Option<F> {
    assert!(name.ends_with(&[0]) && std::mem::size_of::<F>() == std::mem::size_of::<usize>());
    let found = GetProcAddress(module, name.as_ptr())?;
    Some(std::mem::transmute_copy(&found))
}

impl Api {
    fn load(library: &str) -> Option<Api> {
        let name = wide(library);
        let module = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if module.is_null() {
            return None;
        }
        unsafe {
            Some(Api {
                version: entry(module, b"WebAuthNGetApiVersionNumber\0")?,
                cancellation_id: entry(module, b"WebAuthNGetCancellationId\0")?,
                cancel: entry(module, b"WebAuthNCancelCurrentOperation\0")?,
                error_name: entry(module, b"WebAuthNGetErrorName\0")?,
                make: entry(module, b"WebAuthNAuthenticatorMakeCredential\0")?,
                free_attestation: entry(module, b"WebAuthNFreeCredentialAttestation\0")?,
                assertion: entry(module, b"WebAuthNAuthenticatorGetAssertion\0")?,
                free_assertion: entry(module, b"WebAuthNFreeAssertion\0")?,
            })
        }
    }
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| Api::load(LIBRARY)).as_ref()
}

fn guid(b: &[u8; 16]) -> GUID {
    GUID {
        data1: u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        data2: u16::from_le_bytes([b[4], b[5]]),
        data3: u16::from_le_bytes([b[6], b[7]]),
        data4: [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
    }
}

fn guid_bytes(g: &GUID) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[0..4].copy_from_slice(&g.data1.to_le_bytes());
    b[4..6].copy_from_slice(&g.data2.to_le_bytes());
    b[6..8].copy_from_slice(&g.data3.to_le_bytes());
    b[8..16].copy_from_slice(&g.data4);
    b
}

pub(super) fn cancel_operation(id: &[u8; 16]) {
    let g = guid(id);
    if let Some(api) = api() {
        unsafe {
            (api.cancel)(&g);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn error_name(hr: i32) -> String {
    let Some(api) = api() else {
        return String::new();
    };
    let p = unsafe { (api.error_name)(hr) };
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 && n < 256 {
        n += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) })
}

fn error(hr: i32) -> AuthError {
    let name = error_name(hr);
    if hr == CANCELLED || hr == USER_CANCELLED || name == "NotAllowedError" {
        AuthError::Refused
    } else {
        AuthError::Failed(format!("{name} ({:#010x})", hr as u32))
    }
}

struct Call<'a> {
    api: &'static Api,
    cancel: &'a Cancel,
    id: GUID,
}

impl<'a> Call<'a> {
    fn begin(cancel: &'a Cancel) -> Result<Call<'a>, AuthError> {
        let api = api().ok_or_else(|| AuthError::Failed(ABSENT.into()))?;
        let mut id = GUID { data1: 0, data2: 0, data3: 0, data4: [0; 8] };
        let hr = unsafe { (api.cancellation_id)(&mut id) };
        if hr != 0 {
            return Err(error(hr));
        }
        *cancel.id.lock().unwrap_or_else(|e| e.into_inner()) = Some(guid_bytes(&id));
        let call = Call { api, cancel, id };
        if cancel.is_cancelled() {
            return Err(AuthError::Refused);
        }
        Ok(call)
    }

    fn run(&self, mut f: impl FnMut() -> i32) -> i32 {
        let hr = f();
        if hr != BUSY {
            return hr;
        }
        let end = Instant::now() + BUSY_WAIT;
        while Instant::now() < end {
            if self.cancel.is_cancelled() {
                return CANCELLED;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if self.cancel.is_cancelled() {
            return CANCELLED;
        }
        f()
    }
}

impl Drop for Call<'_> {
    fn drop(&mut self) {
        *self.cancel.id.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn client_data(kind: &str) -> Vec<u8> {
    format!(r#"{{"type":"{kind}","challenge":"{CHALLENGE}","origin":"https://{RP_ID}","crossOrigin":false}}"#)
        .into_bytes()
}

impl Authenticator for WebAuthn {
    fn available(&self) -> bool {
        api().is_some_and(|api| unsafe { (api.version)() } >= 4)
    }

    fn make(&mut self, hwnd: isize, cancel: &Cancel) -> Result<Vec<u8>, AuthError> {
        let call = Call::begin(cancel)?;
        let api = call.api;
        let mut cancel_id = call.id;
        let rp_id = wide(RP_ID);
        let rp_name = wide(RP_NAME);
        let user_name = wide(USER_NAME);
        let mut user_id = USER_ID.to_vec();
        let mut client_json = client_data("webauthn.create");
        let mut on: i32 = 1;
        let rp = WEBAUTHN_RP_ENTITY_INFORMATION {
            dwVersion: WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
            pwszId: rp_id.as_ptr(),
            pwszName: rp_name.as_ptr(),
            pwszIcon: null(),
        };
        let user = WEBAUTHN_USER_ENTITY_INFORMATION {
            dwVersion: WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
            cbId: user_id.len() as u32,
            pbId: user_id.as_mut_ptr(),
            pwszName: user_name.as_ptr(),
            pwszIcon: null(),
            pwszDisplayName: user_name.as_ptr(),
        };
        let mut param = WEBAUTHN_COSE_CREDENTIAL_PARAMETER {
            dwVersion: WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION,
            pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
            lAlg: WEBAUTHN_COSE_ALGORITHM_ECDSA_P256_WITH_SHA256,
        };
        let params =
            WEBAUTHN_COSE_CREDENTIAL_PARAMETERS { cCredentialParameters: 1, pCredentialParameters: &mut param };
        let client = WEBAUTHN_CLIENT_DATA {
            dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
            cbClientDataJSON: client_json.len() as u32,
            pbClientDataJSON: client_json.as_mut_ptr(),
            pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
        };
        let mut ext = WEBAUTHN_EXTENSION {
            pwszExtensionIdentifier: WEBAUTHN_EXTENSIONS_IDENTIFIER_HMAC_SECRET,
            cbExtension: std::mem::size_of::<i32>() as u32,
            pvExtension: &mut on as *mut i32 as *mut c_void,
        };
        let mut opts: WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS = unsafe { std::mem::zeroed() };
        opts.dwVersion = WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS_VERSION_3;
        opts.dwTimeoutMilliseconds = TIMEOUT_MS;
        opts.Extensions = WEBAUTHN_EXTENSIONS { cExtensions: 1, pExtensions: &mut ext };
        opts.dwAuthenticatorAttachment = WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM;
        opts.bRequireResidentKey = 0;
        opts.dwUserVerificationRequirement = WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED;
        opts.dwAttestationConveyancePreference = WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE;
        opts.pCancellationId = &mut cancel_id;
        let mut att: *mut WEBAUTHN_CREDENTIAL_ATTESTATION = null_mut();
        let hr = call.run(|| unsafe { (api.make)(hwnd as HWND, &rp, &user, &params, &client, &opts, &mut att) });
        if hr != 0 {
            if !att.is_null() {
                unsafe { (api.free_attestation)(att) };
            }
            return Err(error(hr));
        }
        if att.is_null() {
            return Err(AuthError::Failed("no attestation".into()));
        }
        let (id, hmac) = unsafe {
            let a = &*att;
            let id = if a.pbCredentialId.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(a.pbCredentialId, a.cbCredentialId as usize).to_vec()
            };
            let mut hmac = false;
            for i in 0..a.Extensions.cExtensions as usize {
                let e = &*a.Extensions.pExtensions.add(i);
                if e.pwszExtensionIdentifier.is_null() {
                    continue;
                }
                let mut n = 0;
                while *e.pwszExtensionIdentifier.add(n) != 0 && n < 64 {
                    n += 1;
                }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(e.pwszExtensionIdentifier, n));
                if name == "hmac-secret"
                    && !e.pvExtension.is_null()
                    && e.cbExtension as usize >= std::mem::size_of::<i32>()
                {
                    hmac = *(e.pvExtension as *const i32) != 0;
                }
            }
            (api.free_attestation)(att);
            (id, hmac)
        };
        if !hmac {
            return Err(AuthError::NoHmacSecret);
        }
        if id.is_empty() {
            return Err(AuthError::Failed("no credential id".into()));
        }
        Ok(id)
    }

    fn derive(&mut self, cred: &[u8], salt: &[u8; 32], hwnd: isize, cancel: &Cancel) -> Result<Secret, AuthError> {
        let call = Call::begin(cancel)?;
        let api = call.api;
        let mut cancel_id = call.id;
        let rp_id = wide(RP_ID);
        let mut cred_id = cred.to_vec();
        let mut salt_bytes = *salt;
        let mut client_json = client_data("webauthn.get");
        let client = WEBAUTHN_CLIENT_DATA {
            dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
            cbClientDataJSON: client_json.len() as u32,
            pbClientDataJSON: client_json.as_mut_ptr(),
            pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
        };
        let mut allowed = WEBAUTHN_CREDENTIAL {
            dwVersion: WEBAUTHN_CREDENTIAL_CURRENT_VERSION,
            cbId: cred_id.len() as u32,
            pbId: cred_id.as_mut_ptr(),
            pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
        };
        let mut hmac_salt = WEBAUTHN_HMAC_SECRET_SALT {
            cbFirst: SALT_LEN,
            pbFirst: salt_bytes.as_mut_ptr(),
            cbSecond: 0,
            pbSecond: null_mut(),
        };
        let mut values = WEBAUTHN_HMAC_SECRET_SALT_VALUES {
            pGlobalHmacSalt: &mut hmac_salt,
            cCredWithHmacSecretSaltList: 0,
            pCredWithHmacSecretSaltList: null_mut(),
        };
        let mut opts: WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS = unsafe { std::mem::zeroed() };
        opts.dwVersion = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_6;
        opts.dwTimeoutMilliseconds = TIMEOUT_MS;
        opts.CredentialList = WEBAUTHN_CREDENTIALS { cCredentials: 1, pCredentials: &mut allowed };
        opts.dwAuthenticatorAttachment = WEBAUTHN_AUTHENTICATOR_ATTACHMENT_CROSS_PLATFORM;
        opts.dwUserVerificationRequirement = WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED;
        opts.pHmacSecretSaltValues = &mut values;
        opts.pCancellationId = &mut cancel_id;
        let mut out: *mut WEBAUTHN_ASSERTION = null_mut();
        let hr = call.run(|| unsafe { (api.assertion)(hwnd as HWND, rp_id.as_ptr(), &client, &opts, &mut out) });
        if hr != 0 {
            if !out.is_null() {
                unsafe { (api.free_assertion)(out) };
            }
            return Err(error(hr));
        }
        if out.is_null() {
            return Err(AuthError::Failed("no assertion".into()));
        }
        let value = unsafe {
            let a = &*out;
            let mut value = None;
            if a.dwVersion >= WEBAUTHN_ASSERTION_VERSION_3 && !a.pHmacSecret.is_null() {
                let h = &*a.pHmacSecret;
                if !h.pbFirst.is_null() && h.cbFirst == SALT_LEN {
                    value = Some(Secret::new(std::slice::from_raw_parts(h.pbFirst, h.cbFirst as usize).to_vec()));
                    std::ptr::write_bytes(h.pbFirst, 0, h.cbFirst as usize);
                }
                if !h.pbSecond.is_null() && h.cbSecond > 0 {
                    std::ptr::write_bytes(h.pbSecond, 0, h.cbSecond as usize);
                }
            }
            (api.free_assertion)(out);
            value
        };
        value.ok_or(AuthError::NoHmacSecret)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancellation_id_survives_the_trip_through_bytes() {
        let g = GUID { data1: 0x0123_4567, data2: 0x89ab, data3: 0xcdef, data4: [1, 2, 3, 4, 5, 6, 7, 8] };
        let back = guid(&guid_bytes(&g));
        assert_eq!((back.data1, back.data2, back.data3, back.data4), (g.data1, g.data2, g.data3, g.data4));
    }

    #[test]
    fn a_windows_without_the_library_has_no_webauthn_and_this_one_has_every_entry() {
        assert!(Api::load("haetty-no-such-library.dll").is_none());
        assert!(Api::load(LIBRARY).is_some());
    }
}
