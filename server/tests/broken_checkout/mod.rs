//! A checkout that breaks at one step of a map's move, for the tests of every such move.
use std::{fs, io, path::Path};
use studio_server::map_draft::CheckoutIo;

/// A checkout where the move goes wrong at the step `at`: it `stops` there as a killed plotkeeper does, or the step fails.
pub(crate) struct Broken {
    pub(crate) at: &'static str,
    pub(crate) stops: bool,
}

impl Broken {
    fn at(&self, step: &str) -> io::Result<()> {
        if self.at != step {
            return Ok(());
        }
        assert!(!self.stops, "stopped at {step}");
        Err(io::Error::new(io::ErrorKind::StorageFull, "disk full"))
    }
}

impl CheckoutIo for Broken {
    fn write(&self, file: &mut fs::File, bytes: &[u8]) -> io::Result<()> {
        let (half, rest) = bytes.split_at(bytes.len() / 2);
        io::Write::write_all(file, half)?;
        self.at("half copied")?;
        io::Write::write_all(file, rest)?;
        self.at("copied")
    }
    fn sync(&self, file: &fs::File) -> io::Result<()> {
        file.sync_all()?;
        self.at("synced")
    }
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.at("in its place")?;
        let back = fs::read(path)?;
        self.at("read back")?;
        if self.at == "reads back differently" {
            return Ok(b"different".to_vec());
        }
        Ok(back)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        self.at("not removed")?;
        fs::remove_file(path)?;
        self.at("removed")
    }
}
