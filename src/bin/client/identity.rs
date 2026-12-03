//! Device key storage, protected with DPAPI for the current Windows user.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::slice;

use homemesh::crypto::Keypair;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use zeroize::{Zeroize, Zeroizing};

/// An existing key that cannot be read is an error and is never replaced.
pub fn load_or_create(path: &Path) -> io::Result<Keypair> {
    match fs::read(path) {
        Ok(protected) => {
            let bytes = dpapi(&protected, false)?;
            let (private, public) = bytes
                .split_first_chunk()
                .and_then(|(private, rest)| Some((private, rest.try_into().ok()?)))
                .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "damaged device key"))?;
            Ok(Keypair {
                private: Zeroizing::new(*private),
                public,
            })
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let keys = Keypair::generate();
            let bytes = Zeroizing::new([*keys.private, keys.public].concat());
            let protected = dpapi(&bytes, true)?;
            File::create_new(path)?.write_all(&protected)?;
            Ok(keys)
        }
        Err(error) => Err(error),
    }
}

fn dpapi(input: &[u8], protect: bool) -> io::Result<Zeroizing<Vec<u8>>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(io::Error::other)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: both blobs are valid for the call, the input is only read, and the other
    // pointers are optional.
    let succeeded = unsafe {
        if protect {
            CryptProtectData(&input, null(), null(), null(), null(), flags, &mut output)
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                flags,
                &mut output,
            )
        }
    };
    if succeeded == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the system returns a buffer of this size, which we own and free once.
    unsafe {
        let buffer = slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let result = Zeroizing::new(buffer.to_vec());
        buffer.zeroize();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_survives_restart_and_is_not_stored_in_the_clear() {
        let path = std::env::temp_dir().join(format!("homemesh-key-{}", std::process::id()));
        let created = load_or_create(&path).unwrap();
        let loaded = load_or_create(&path).unwrap();
        let stored = fs::read(&path).unwrap();
        fs::write(&path, b"damaged").unwrap();
        let damaged = load_or_create(&path);
        let kept = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();

        assert_eq!(*created.private, *loaded.private);
        assert_eq!(created.public, loaded.public);
        assert!(!stored.windows(32).any(|part| part == *created.private));
        assert!(damaged.is_err());
        assert_eq!(kept, b"damaged");
    }
}
