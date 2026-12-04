//! Gateway key storage: a file that only the service account can read.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use homemesh::crypto::Keypair;
use zeroize::Zeroizing;

/// An existing key that cannot be read is an error and is never replaced.
pub fn load_or_create(path: &Path) -> io::Result<Keypair> {
    match fs::read(path).map(Zeroizing::new) {
        Ok(bytes) => {
            let (private, public) = bytes
                .split_first_chunk()
                .and_then(|(private, rest)| Some((private, rest.try_into().ok()?)))
                .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "damaged Gateway key"))?;
            Ok(Keypair {
                private: Zeroizing::new(*private),
                public,
            })
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let keys = Keypair::generate();
            let bytes = Zeroizing::new([*keys.private, keys.public].concat());
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            Ok(keys)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn key_survives_restart_and_is_private() {
        let path = std::env::temp_dir().join(format!("homemesh-gateway-{}", std::process::id()));
        let created = load_or_create(&path).unwrap();
        let loaded = load_or_create(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        fs::write(&path, b"damaged").unwrap();
        let damaged = load_or_create(&path);
        let kept = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();

        assert_eq!(*created.private, *loaded.private);
        assert_eq!(created.public, loaded.public);
        assert_eq!(mode & 0o777, 0o600);
        assert!(damaged.is_err());
        assert_eq!(kept, b"damaged");
    }
}
