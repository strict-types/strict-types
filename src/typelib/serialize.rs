// Strict encoding schema library, implementing validation and parsing of strict encoded data
// against a schema.
//
// SPDX-License-Identifier: Apache-2.0
//
// Designed in 2019-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
// Written in 2024-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright (C) 2022-2025 Laboratories for Ubiquitous Deterministic Computing (UBIDECO),
//                         Institute for Distributed and Cognitive Systems (InDCS), Switzerland.
// Copyright (C) 2022-2025 Dr Maxim Orlovsky.
// All rights under the above copyrights are reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except
// in compliance with the License. You may obtain a copy of the License at
//
//        http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software distributed under the License
// is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express
// or implied. See the License for the specific language governing permissions and limitations under
// the License.

//! Textual (`Display`), file-based (`serialize`), and ASCII-armored serialization for
//! [`TypeLib`] and [`SymbolicLib`].

use core::fmt::{self, Display, Formatter};
#[cfg(feature = "std")]
use std::io;
#[cfg(feature = "std")]
use std::path::Path;

#[cfg(feature = "std")]
use amplify::confined::U24MAX;
use baid64::DisplayBaid64;

#[cfg(feature = "std")]
use crate::{StlFormat, StrictEncode, StrictWriter};
use crate::{SymbolicLib, TypeLib};

#[cfg(feature = "std")]
impl TypeLib {
    /// Writes this [`TypeLib`] in `format` (`.sty`, `.stl`, or `.sta`) either to
    /// `<dir>/<Name>@<ver>.<format>` or to `stdout` when `dir` is `None`.
    pub fn serialize(
        &self,
        format: StlFormat,
        dir: Option<impl AsRef<Path>>,
        ver: &'static str,
        header: Option<&'static str>,
    ) -> io::Result<()> {
        use std::fs;
        use std::io::stdout;

        let id = self.id();
        let mut file = match dir {
            None => Box::new(stdout()) as Box<dyn io::Write>,
            Some(dir) => {
                let mut filename = dir.as_ref().to_owned();
                filename.push(format!("{}@{ver}.{format}", self.name));
                Box::new(fs::File::create(filename)?) as Box<dyn io::Write>
            }
        };

        match format {
            StlFormat::Binary => {
                self.strict_write(StrictWriter::std_stream::<U24MAX>(file))?;
            }
            #[cfg(feature = "armor")]
            StlFormat::Armored => {
                use armor::AsciiArmor;
                writeln!(file, "{}", self.to_ascii_armored_string())?;
            }
            StlFormat::Source => {
                writeln!(
                    file,
                    "{{-\n  Id: {id:+}\n  Name: {}\n  Version: {ver}{}\n-}}\n",
                    self.name,
                    header.unwrap_or_default()
                )?;
                writeln!(
                    file,
                    "{}",
                    self.to_symbolic().expect("invalid library data")
                )?;
            }
        }

        Ok(())
    }
}

#[cfg(feature = "std")]
impl SymbolicLib {
    /// Writes this [`SymbolicLib`] in `.sty` format either to `<dir>/<Name>@<ver>.sty` or to
    /// `stdout` when `dir` is `None`.
    pub fn serialize(
        &self,
        dir: Option<impl AsRef<Path>>,
        ver: &'static str,
        header: Option<&'static str>,
    ) -> io::Result<()> {
        use std::fs;
        use std::io::stdout;

        let mut file = match dir {
            None => Box::new(stdout()) as Box<dyn io::Write>,
            Some(dir) => {
                let mut filename = dir.as_ref().to_owned();
                filename.push(format!("{}@{ver}.sty", self.name()));
                Box::new(fs::File::create(filename)?) as Box<dyn io::Write>
            }
        };

        writeln!(
            file,
            "{{-\n  Name: {}\n  Version: {ver}{}\n-}}\n",
            self.name(),
            header.unwrap_or_default()
        )?;
        writeln!(file, "{self}")?;

        Ok(())
    }
}

impl Display for SymbolicLib {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "@context")?;
        writeln!(f, "typelib {}", self.name())?;
        writeln!(f)?;
        for dep in self.dependencies() {
            writeln!(f, "import {dep}")?;
            if let Some(index) = self.extern_types().get(&dep.name) {
                for (sem_id, name) in index {
                    writeln!(f, "  use {name}#{}", sem_id.to_baid64_mnemonic())?;
                }
                writeln!(f)?;
            }
        }
        if self.dependencies().is_empty() {
            f.write_str("-- no dependencies\n")?;
        }
        writeln!(f)?;
        let type_ids = self.type_ids();
        let width = f.width().unwrap_or(17);
        for (name, ty) in self.types() {
            if !f.alternate()
                && let Some(sem_id) = type_ids.get(name)
            {
                let mnemo = sem_id.to_baid64_mnemonic();
                writeln!(f, "@mnemonic({mnemo})")?;
            }
            write!(f, "data {name:width$} : ")?;
            Display::fmt(ty, f)?;
            writeln!(f)?;
            writeln!(f)?;
        }
        Ok(())
    }
}

impl Display for TypeLib {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "typelib {} -- {}", self.name, self.id())?;
        writeln!(f)?;
        for dep in &self.dependencies {
            writeln!(f, "import {dep}")?;
        }
        if self.dependencies.is_empty() {
            f.write_str("-- no dependencies")?;
        }
        writeln!(f)?;
        writeln!(f)?;
        let width = f.width().unwrap_or(17);
        for (name, ty) in &self.types {
            writeln!(f, "data {name:width$} : {ty}\n")?;
        }
        Ok(())
    }
}

#[cfg(feature = "armor")]
mod _armor {
    use alloc::string::ToString;
    use alloc::vec::Vec;

    use armor::ArmorHeader;

    use crate::typelib::TypeLibId;
    use crate::util::strict_armor::impl_ascii_armor;
    use crate::{StrictArmor, TypeLib};

    impl StrictArmor for TypeLib {
        type Id = TypeLibId;
        const PLATE_TITLE: &'static str = "STRICT TYPE LIB";

        fn armor_id(&self) -> Self::Id { self.id() }
        fn armor_headers(&self) -> Vec<ArmorHeader> {
            let mut headers = vec![ArmorHeader::new("Name", self.name.to_string())];
            if !self.dependencies.is_empty() {
                headers.push(ArmorHeader::with(
                    "Dependencies",
                    self.dependencies.iter().map(ToString::to_string),
                ));
            }
            headers
        }
    }

    impl_ascii_armor!(TypeLib);
}

#[cfg(test)]
mod test {
    use alloc::format;
    use alloc::string::ToString as _;

    use crate::stl::{std_stl, std_sym, strict_types_stl};

    #[test]
    fn typelib_and_symbolic_display_formatting() {
        let std = std_stl();
        let std_disp = std.to_string();
        assert!(std_disp.contains("-- no dependencies"));

        let st = strict_types_stl();
        let st_disp = format!("{st:24}");
        assert!(st_disp.contains("import Std#"));
        assert!(st_disp.contains("data Dependency               :"));

        let sym = std_sym();
        let sym_disp = format!("{sym:24}");
        assert!(sym_disp.contains("-- no dependencies"));
        assert!(sym_disp.contains("data Bool                     :"));
    }

    #[cfg(all(feature = "std", not(target_arch = "wasm32")))]
    #[test]
    fn serialize_symbolic_and_typelib_to_files() {
        use std::{env, fs};

        use crate::StlFormat;

        let dir = env::temp_dir().join(format!("strict-types-ser-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let sym = std_sym();
        sym.serialize(Some(&dir), "0.1.0", Some("\n  Note: test"))
            .unwrap();
        let sty_text = fs::read_to_string(dir.join("Std@0.1.0.sty")).unwrap();
        assert!(sty_text.contains("Note: test"));
        sym.serialize(Some(&dir), "0.1.0", None).unwrap();

        let stl = std_stl();
        stl.serialize(StlFormat::Source, Some(&dir), "0.1.0", None)
            .unwrap();
        stl.serialize(StlFormat::Binary, Some(&dir), "0.1.0", None)
            .unwrap();
        #[cfg(feature = "armor")]
        stl.serialize(StlFormat::Armored, Some(&dir), "0.1.0", None)
            .unwrap();

        let _ = fs::remove_dir_all(&dir);
    }
}
