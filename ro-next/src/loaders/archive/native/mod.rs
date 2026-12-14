//! A GRF file containing game assets.
mod builder;
mod mixcrypt;

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Deref;
use std::path::Path;
use std::sync::Mutex;

use blake3::Hasher;
use flate2::bufread::ZlibDecoder;
use ragnarok_bytes::{ByteReader, FixedByteSize, FromBytes};
use ragnarok_formats::archive::{AssetTable, FileTableRow, Header};
#[cfg(feature = "debug")]
use ro_next_debug::logging::{Colorize, Timer, print_debug};

pub use self::builder::NativeArchiveBuilder;
use crate::loaders::archive::Archive;
use crate::loaders::archive::native::mixcrypt::decrypt_file_data;

/// Represents a GRF file. GRF Files are an archive to store game assets.
/// Each GRF contains a [`Header`] with metadata (number of files, size,
/// etc.) and a table [`AssetTable`] with information about individual assets.
type FileTable = HashMap<String, FileEntry>;

/// One entry of the GRF file table. GRF 0x200 stores a 32-bit offset, the
/// "Event Horizon" 0x300 fork stores 64-bit offsets so archives can exceed
/// 4 GiB.
struct FileEntry {
    compressed_size: u32,
    compressed_size_aligned: u32,
    uncompressed_size: u32,
    flags: u8,
    offset: u64,
}

pub struct NativeArchive {
    file_table: FileTable,
    file_handle: Mutex<File>,
}

impl Archive for NativeArchive {
    fn from_path(path: &Path) -> Self {
        #[cfg(feature = "debug")]
        let timer = Timer::new_dynamic(format!("load game data from {}", path.display().magenta()));

        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(error) => {
                panic!("Unable to find archive {path:?}, does the file exist in the `archive` directory?\nError: {error:?}");
            }
        };

        let header_size = Header::size_in_bytes();
        let mut file_header_buffer = vec![0u8; header_size];
        file.read_exact(&mut file_header_buffer).unwrap();

        // "Event Horizon" (0x300) is the newer Gravity archive fork: the same
        // 46-byte header, but the table offset is 64-bit, followed by the file
        // count and version instead of the 0x200 layout.
        let event_horizon = file_header_buffer.starts_with(b"Event Horizon");
        let (file_count, table_position, version) = match event_horizon {
            true => {
                let version = u32::from_le_bytes(file_header_buffer[42..46].try_into().unwrap());
                assert_eq!(version, 0x300, "unsupported grf version");

                let table_offset = u64::from_le_bytes(file_header_buffer[30..38].try_into().unwrap());
                let file_count = u32::from_le_bytes(file_header_buffer[38..42].try_into().unwrap());
                // 0x300 has an extra u32 before the asset table.
                (file_count as usize, header_size as u64 + table_offset + 4, version)
            }
            false => {
                let file_header = Header::from_bytes(&mut ByteReader::without_metadata(&file_header_buffer)).unwrap();
                assert_eq!(file_header.version, 0x200, "invalid grf version");
                (
                    file_header.get_file_count(),
                    header_size as u64 + file_header.file_table_offset as u64,
                    file_header.version,
                )
            }
        };

        file.seek(SeekFrom::Start(table_position)).unwrap();
        let mut file_table_buffer = vec![0; AssetTable::size_in_bytes()];

        file.read_exact(&mut file_table_buffer).unwrap();
        let file_table = AssetTable::from_bytes(&mut ByteReader::without_metadata(&file_table_buffer)).expect("can't read file table");

        let mut compressed_file_table_buffer = vec![0u8; file_table.compressed_size as usize];
        file.read_exact(&mut compressed_file_table_buffer).unwrap();

        let mut decoder = ZlibDecoder::new(compressed_file_table_buffer.as_slice());
        let mut decompressed = Vec::with_capacity(file_table.uncompressed_size as usize);
        decoder.read_to_end(&mut decompressed).expect("can't decompress file table");

        let mut file_table_byte_reader = ByteReader::without_metadata(&decompressed);
        let mut assets = HashMap::with_capacity(file_count);

        for _index in 0..file_count {
            let file_name = String::from_bytes(&mut file_table_byte_reader).unwrap().to_lowercase();
            let compressed_size = u32::from_bytes(&mut file_table_byte_reader).unwrap();
            let compressed_size_aligned = u32::from_bytes(&mut file_table_byte_reader).unwrap();
            let uncompressed_size = u32::from_bytes(&mut file_table_byte_reader).unwrap();
            let flags = u8::from_bytes(&mut file_table_byte_reader).unwrap();
            let offset = match version {
                0x300 => u64::from_bytes(&mut file_table_byte_reader).unwrap(),
                _ => u32::from_bytes(&mut file_table_byte_reader).unwrap() as u64,
            };

            assets.insert(
                file_name,
                FileEntry {
                    compressed_size,
                    compressed_size_aligned,
                    uncompressed_size,
                    flags,
                    offset,
                },
            );
        }

        #[cfg(feature = "debug")]
        timer.stop();

        // TODO: only take 64..? bytes so that loaded game archives can be extended
        //       as well.
        Self {
            file_table: assets,
            file_handle: Mutex::new(file),
        }
    }

    fn file_exists(&self, asset_path: &str) -> bool {
        self.file_table.contains_key(asset_path)
    }

    fn get_file_by_path(&self, asset_path: &str) -> Option<Vec<u8>> {
        self.file_table.get(asset_path).map(|file_information| {
            let mut compressed_file_buffer = vec![0u8; file_information.compressed_size_aligned as usize];

            let position = file_information.offset + Header::size_in_bytes() as u64;

            {
                // Since the calling threads are sharing the IO bandwidth anyhow, I don't think
                // we need to allow this to run in parallel.
                let mut file_handle = self.file_handle.lock().unwrap();
                file_handle.seek(SeekFrom::Start(position)).unwrap();
                file_handle
                    .read_exact(&mut compressed_file_buffer)
                    .expect("can't read archive content");
            }

            decrypt_file_data(file_information.flags, file_information.compressed_size, &mut compressed_file_buffer);

            let mut decoder = ZlibDecoder::new(compressed_file_buffer.as_slice());
            let mut decompressed = Vec::with_capacity(file_information.uncompressed_size as usize);
            decoder.read_to_end(&mut decompressed).expect("can't decompress archive content");

            decompressed
        })
    }

    fn get_files_with_extension(&self, files: &mut Vec<String>, extensions: &[&str]) {
        let found_files = self
            .file_table
            .iter()
            .filter(|(file_name, row)| row.flags == 0x01 && extensions.iter().any(|extension| file_name.ends_with(extension)))
            .map(|(file_name, _)| file_name.clone());

        files.extend(found_files);
    }

    fn hash(&self, hasher: &mut Hasher) {
        let file = self.file_handle.lock().unwrap();
        if let Err(_err) = hasher.update_reader(file.deref()) {
            #[cfg(feature = "debug")]
            print_debug!("Can't hash native archive: {:?}", _err);
        }
    }
}
