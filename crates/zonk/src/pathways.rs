//! Finds teachers' pathways in `zonk/pathways/` on the SD card. `zonk-pathways` opens them, and
//! `zonk-web` serves them.

use zonk_errors::ZonkError;
use zonk_pathways::{PathwayFiles, read_pathways_in};

use crate::settings::Machine;

/// Every pathway in the teacher's folder that could be read, and why the others couldn't. No
/// `pathways` folder is normal, and no problem.
pub fn pathway_files(machine: &Machine) -> (Vec<PathwayFiles>, Vec<ZonkError>) {
    read_pathways_in(&machine.teacher_folder.join("pathways"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn pathways_come_from_the_pathways_folder_on_the_card() {
        let folder = tempfile::tempdir().unwrap();
        let machine = Machine {
            teacher_folder: folder.path().join("card"),
            ..Machine::default()
        };
        assert_eq!(pathway_files(&machine), (Vec::new(), Vec::new()));
        let week = machine.teacher_folder.join("pathways/Week");
        fs::create_dir_all(week.join("Day")).unwrap();
        fs::write(week.join("Pathway.md"), "---\ntitle: Week\n---\n").unwrap();
        fs::write(week.join("Day/Lesson.md"), "Words.").unwrap();
        let (files, problems) = pathway_files(&machine);
        assert_eq!(problems, []);
        let ids: Vec<&str> = files.iter().map(|files| files.id.as_str()).collect();
        assert_eq!(ids, ["Week"]);
    }
}
