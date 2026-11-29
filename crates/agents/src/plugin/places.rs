//! The files of the places an agent part names, such as where its
//! sessions or its spend is (spec 2026-11-19-agent-plugins, Decision
//! 6): the host lists them, and asks the part to read each one that
//! changed as the kind of its place.

use std::collections::HashMap;
use std::path::PathBuf;

use otty_plugin_host::agents::agent::{Place, PlaceItem};
use otty_plugin_process::CalledPart;

use crate::file_stamp::FileStamp;
use crate::plugin::values::time_of;

/// The files of `places` of `part`, by path, each as the part is asked to
/// read it: with its size, its change time and the kind of its place. A
/// place whose glob the host refused gives no files.
pub(crate) fn place_items(
    part: &CalledPart,
    places: &[Place],
) -> HashMap<PathBuf, PlaceItem> {
    let mut items = HashMap::new();

    for place in places {
        let found = part.plugin().list_files(&place.glob);
        let files = match found {
            Ok(files) => files,
            Err(error) => {
                log::warn!(
                    "the place {} of the part {} was not listed: {error:?}",
                    place.glob,
                    part.part()
                );
                Vec::new()
            },
        };

        for file in files {
            let path = PathBuf::from(&file.path);
            items.insert(
                path,
                PlaceItem {
                    file,
                    kind: place.kind,
                },
            );
        }
    }

    items
}

/// Each file of `items` with its stamp: its size and change time as the
/// host listed it, so no file is asked about again. A change time of 0 is
/// one the system did not tell.
pub(crate) fn listed_stamps(
    items: &HashMap<PathBuf, PlaceItem>,
) -> Vec<(PathBuf, FileStamp)> {
    items
        .iter()
        .map(|(path, item)| {
            let changed_ms = item.file.changed_ms;
            let changed_at = (changed_ms > 0).then(|| time_of(changed_ms));

            (path.clone(), FileStamp::new(item.file.size, changed_at))
        })
        .collect()
}
