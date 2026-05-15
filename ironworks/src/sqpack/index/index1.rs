use std::{
	collections::{BTreeSet, HashMap},
	io::SeekFrom,
};

use binrw::binread;

use crate::error::{Error, ErrorValue, Result};

use super::{
	crc::crc32,
	shared::{FileMetadata, IndexHeader, SqPackHeader},
};

#[binread]
#[derive(Debug)]
#[br(little)]
struct Entry {
	hash: u64,
	#[br(pad_after = 4)]
	file_metadata: FileMetadata,
	// padding: u32,
}

impl Entry {
	const SIZE: u32 = 16;
}

#[binread]
#[derive(Debug)]
#[br(little)]
pub struct Index1 {
	#[br(temp)]
	sqpack_header: SqPackHeader,

	#[br(temp, seek_before = SeekFrom::Start(sqpack_header.size.into()))]
	index_header: IndexHeader,

	#[br(
		temp,
		seek_before = SeekFrom::Start(index_header.index_data.offset.into()),
		count = index_header.index_data.size / Entry::SIZE,
	)]
	indexes: Vec<Entry>,

	#[br(temp, calc = indexes.iter().map(|entry| (
		entry.file_metadata.data_file_id,
		entry.file_metadata.offset
	)).collect())]
	offsets: BTreeSet<(u8, u64)>,

	#[br(calc = indexes.iter().fold(HashMap::with_capacity(indexes.len()), |mut lookup, entry| {
		let metadata = entry.file_metadata.clone();
		let size = offsets
			.range((metadata.data_file_id, metadata.offset + 1)..)
			.next()
			.and_then(|(dat_id, offset)| match *dat_id == metadata.data_file_id {
				true => Some(offset - metadata.offset),
				false => None,
			});

		lookup.entry(entry.hash).or_insert((metadata, size));
		lookup
	}))]
	lookup: HashMap<u64, (FileMetadata, Option<u64>)>,
}

impl Index1 {
	pub fn find(&self, path: &str) -> Result<(FileMetadata, Option<u64>)> {
		// Calculate the Index1 hash of the path
		let hashed_segments = path
			.rsplitn(2, '/')
			.map(|segment| crc32(segment.as_bytes()))
			.collect::<Vec<_>>();

		let hash = match hashed_segments[..] {
			[file, directory] => (directory as u64) << 32 | file as u64,
			_ => {
				return Err(Error::Invalid(
					ErrorValue::Path(path.into()),
					"Paths must contain at least two segments.".into(),
				));
			}
		};

		self.lookup
			.get(&hash)
			.cloned()
			.ok_or_else(|| Error::NotFound(ErrorValue::Path(path.into())))
	}
}
