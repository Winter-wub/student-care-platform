//! A Module's say in "Download all data" (#240).

use crate::ModuleRegistrar;

impl ModuleRegistrar {
    /// Leaves every table whose name starts with `prefix` out of "Download
    /// all data" (`/admin/backups/export.xlsx`), like the Core's own
    /// operational tables: for a Module's tables that hold correspondence
    /// or other text nobody should take home in a spreadsheet of the
    /// institution's records. A prefix, not a list, so a table the Module
    /// adds later is left out too: name all of them alike (`inbox_`).
    ///
    /// Only that one download changes. The nightly Backup keeps the tables,
    /// and `kernel.backup.download` still downloads each one alone.
    /// `build()` refuses an empty prefix
    /// ([`crate::BuildError::EmptyTablePrefix`]).
    pub fn leave_out_of_download_all(&mut self, prefix: &'static str) -> &mut Self {
        self.left_out.push(prefix);
        self
    }
}
