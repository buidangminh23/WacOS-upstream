use std::io::{self, Read, Seek};
use std::ops::Deref;
use zip::result::ZipResult;

#[cfg(feature = "aes-crypto")]
pub use zip::AesMode;
pub use zip::{result, write, CompressionMethod, DateTime, ZipWriter};

pub struct ZipArchive<R>(zip::ZipArchive<R>);

impl<R: Read + Seek> ZipArchive<R> {
    pub fn new(reader: R) -> ZipResult<Self> {
        zip::ZipArchive::new(reader).map(Self)
    }

    pub fn name_for_index(&self, index: usize) -> Option<String> {
        self.0
            .name_for_index(index)?
            .ok()
            .map(|name| name.into_owned())
    }

    pub fn by_index_raw(&mut self, index: usize) -> ZipResult<read::ZipFile<'_, R>> {
        read::ZipFile::open(self.0.by_index_raw(index)?)
    }

    pub fn by_index(&mut self, index: usize) -> ZipResult<read::ZipFile<'_, R>> {
        read::ZipFile::open(self.0.by_index(index)?)
    }

    pub fn by_index_decrypt(
        &mut self,
        index: usize,
        password: &[u8],
    ) -> ZipResult<read::ZipFile<'_, R>> {
        read::ZipFile::open(self.0.by_index_decrypt(index, password)?)
    }

    pub fn by_name(&mut self, name: &str) -> ZipResult<read::ZipFile<'_, R>> {
        read::ZipFile::open(self.0.by_name(name)?)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub mod read {
    use super::*;

    pub struct ZipFile<'a, R: Read> {
        inner: zip::read::ZipFile<'a, R>,
        name: String,
        offset: u64,
    }

    impl<'a, R: Read> ZipFile<'a, R> {
        pub(super) fn open(inner: zip::read::ZipFile<'a, R>) -> ZipResult<Self> {
            let name = inner.name()?.into_owned();
            let offset = inner.data_start().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "Missing ZIP data offset")
            })?;
            Ok(Self {
                inner,
                name,
                offset,
            })
        }

        pub fn name(&self) -> &str {
            &self.name
        }

        pub fn data_start(&self) -> u64 {
            self.offset
        }
    }

    impl<'a, R: Read> Deref for ZipFile<'a, R> {
        type Target = zip::read::ZipFile<'a, R>;

        fn deref(&self) -> &Self::Target {
            &self.inner
        }
    }

    impl<R: Read> Read for ZipFile<'_, R> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.inner.read(buffer)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use write::SimpleFileOptions;

    fn sample(method: CompressionMethod) -> ZipResult<ZipArchive<Cursor<Vec<u8>>>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer.add_directory("folder/", SimpleFileOptions::default())?;
        writer.start_file(
            "folder/δ.txt",
            SimpleFileOptions::default().compression_method(method),
        )?;
        writer.write_all(b"sample")?;
        ZipArchive::new(writer.finish()?)
    }

    #[test]
    fn metadata_and_bytes_agree_across_readers() -> ZipResult<()> {
        for method in [
            CompressionMethod::Stored,
            CompressionMethod::Deflated,
            CompressionMethod::Bzip2,
        ] {
            let mut archive = sample(method)?;
            assert_eq!(archive.len(), 2);
            assert!(!archive.is_empty());
            assert!(archive.by_index_raw(0)?.is_dir());
            let name = "folder/δ.txt";
            assert_eq!(archive.name_for_index(1).as_deref(), Some(name));
            let offset = archive.by_index_raw(1)?.data_start();
            let mut file = archive.by_index(1)?;
            assert_eq!(file.name(), name);
            assert_eq!(file.data_start(), offset);
            assert_eq!(file.size(), 6);
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            assert_eq!(bytes, b"sample");
            drop(file);
            assert_eq!(archive.by_name(name)?.name(), name);
        }
        Ok(())
    }

    #[test]
    fn missing_entries_remain_errors() -> ZipResult<()> {
        let mut archive = sample(CompressionMethod::Stored)?;
        assert!(archive.name_for_index(2).is_none());
        assert!(archive.by_index(2).is_err());
        assert!(archive.by_index_raw(2).is_err());
        assert!(archive.by_name("missing").is_err());
        Ok(())
    }
}
