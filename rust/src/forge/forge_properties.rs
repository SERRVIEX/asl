// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;

use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_runtime::ForgeGlobal;
use crate::forge::forge_strings::{ForgeStrings, ForgeTemporaries};
use crate::forge::sweeper::Sweeper;
use crate::semantics::r#type::TypeKind;

/// Fields added through any: string keys and boxed values, traced only while their object is live.
pub struct ForgeProperties;

struct ForgePropertiesStatics {
    objects: HashMap<usize, usize>,
    immortals: HashMap<usize, usize>,
    embedded: HashMap<usize, Vec<usize>>,
}

static STATICS: ForgeGlobal<ForgePropertiesStatics> =
    ForgeGlobal::new(|| ForgePropertiesStatics { objects: HashMap::new(), immortals: HashMap::new(), embedded: HashMap::new() });

impl ForgeProperties {
    pub fn roots() -> Vec<usize> {
        unsafe { (*STATICS.get()).immortals.values().copied().collect() }
    }

    pub unsafe fn storage(target: *mut u64) -> *mut u64 {
        if !target.is_null() && (*target & Sweeper::PROPERTIES_BIT) != 0 {
            (*STATICS.get()).objects[&(target as usize)] as *mut u64
        } else {
            std::ptr::null_mut()
        }
    }

    pub unsafe fn pairs<'a>(target: *mut u64) -> &'a [u64] {
        let storage = Self::storage(target);
        if storage.is_null() {
            &[]
        } else {
            std::slice::from_raw_parts(storage.add(2), *storage.add(1) as usize)
        }
    }

    pub unsafe fn get(target: *mut u64, name: &str, value: &mut u64) -> bool {
        let pairs = Self::pairs(target);
        let name: Vec<u16> = name.encode_utf16().collect();
        let mut i = 0;
        while i < pairs.len() && pairs[i] != 0 {
            if ForgeStrings::span(pairs[i] as *mut u64) == &name[..] {
                *value = pairs[i + 1];
                return true;
            }

            i += 2;
        }

        *value = 0;
        false
    }

    pub unsafe fn set(f: *mut u64, target: *mut u64, name: &str, value: *mut u64) {
        ForgeTemporaries::hold(target);
        ForgeTemporaries::hold(value);
        let units: Vec<u16> = name.encode_utf16().collect();
        let mut storage = Self::storage(target);
        let length = if storage.is_null() { 0 } else { *storage.add(1) as usize };
        let mut at = 0usize;
        while at < length && *storage.add(2 + at) != 0 {
            if ForgeStrings::span(*storage.add(2 + at) as *mut u64) == &units[..] {
                *storage.add(3 + at) = value as u64;
                ForgeTemporaries::release(2);
                return;
            }

            at += 2;
        }

        if at == length {
            let grown = std::cmp::max(8, length * 2);
            let made = Sweeper::allocate(f, 2 + grown as i64, Sweeper::header(Sweeper::KIND_ARRAY, ForgeArrays::info(TypeKind::Any)));
            *made.add(1) = grown as u64;
            for i in 0..length {
                *made.add(2 + i) = *storage.add(2 + i);
            }

            let s = STATICS.get();
            (*s).objects.insert(target as usize, made as usize);
            if length == 0 && (*target & Sweeper::EMBEDDED_BIT) != 0 {
                let owner = *target.sub(1) as *mut u64;
                (*s).embedded.entry(owner as usize).or_default().push(target as usize);
                *owner |= Sweeper::EMBEDDED_PROPERTIES_BIT;
            }

            if (*target & Sweeper::IMMORTAL_BIT) != 0 {
                (*s).immortals.insert(target as usize, made as usize);
            }

            *target |= Sweeper::PROPERTIES_BIT;
            storage = made;
        }

        // The `finally` of the C#: released on every way out
        *storage.add(2 + at) = ForgeStrings::make(f, name) as u64;
        *storage.add(3 + at) = value as u64;
        ForgeTemporaries::release(2);
    }

    pub fn forget(target: *mut u64) {
        unsafe {
            let s = STATICS.get();
            (*s).objects.remove(&(target as usize));
            (*s).immortals.remove(&(target as usize));
            if let Some(values) = (*s).embedded.remove(&(target as usize)) {
                for value in values {
                    (*s).objects.remove(&value);
                }
            }
        }
    }
}
