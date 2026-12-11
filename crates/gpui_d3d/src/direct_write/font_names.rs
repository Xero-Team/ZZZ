//! Font family names and OpenType feature tags as DirectWrite reports them.

use ::util::{ResultExt as _, maybe};
use anyhow::Result;
use gpui::{Font, FontFeatures};
use windows::{Win32::Graphics::DirectWrite::*, core::*};

use super::{font_style_from_dwrite, font_weight_from_dwrite};

pub(crate) fn get_font_names_from_collection(
    collection: &IDWriteFontCollection1,
    locale: &HSTRING,
) -> Vec<String> {
    // SAFETY: indices are below `GetFontFamilyCount()`, and every object this
    // reads is owned by `collection` or by a local of this loop.
    unsafe {
        let mut result = Vec::new();
        let family_count = collection.GetFontFamilyCount();
        for index in 0..family_count {
            let Some(font_family) = collection.GetFontFamily(index).log_err() else {
                continue;
            };
            let Some(localized_family_name) = font_family.GetFamilyNames().log_err() else {
                continue;
            };
            let Some(family_name) = get_name(localized_family_name, locale).log_err() else {
                continue;
            };
            result.push(family_name);
        }

        result
    }
}

/// The typographic family names of a collection's fonts, in the locale's
/// language where a font has it.
pub(crate) fn get_typographic_names_from_collection(
    collection: &IDWriteFontCollection1,
    locale: &HSTRING,
) -> impl Iterator<Item = String> {
    // SAFETY: `collection` is a valid font collection, and `locale` outlives
    // the call.
    let names = unsafe {
        maybe!({
            collection
                .GetFontSet()
                .log_err()?
                .GetPropertyValues2(DWRITE_FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME, locale)
                .log_err()
        })
    };
    names.into_iter().flat_map(|names| {
        // SAFETY: `names` is a valid string list.
        let count = unsafe { names.GetCount() };
        (0..count).filter_map(move |index| {
            // SAFETY: `index` is below the list's count, and `name` has room
            // for the string and its null terminator.
            unsafe {
                let length = names.GetStringLength(index).log_err()? as usize;
                let mut name = vec![0u16; length + 1];
                names.GetString(index, &mut name).log_err()?;
                Some(String::from_utf16_lossy(&name[..length]))
            }
        })
    })
}

/// Returns the weight-stretch-style family name of the fonts in `fontset` whose
/// typographic family name is `typographic_family`.
///
/// `IDWriteFontSet::GetMatchingFonts` and text formats only match the
/// weight-stretch-style family name. A font with axes other than weight,
/// stretch and style, such as a variable font with a `MONO` axis, puts those
/// axes' instance names in that name ("Google Sans Code Monospace"), so its
/// typographic family name ("Google Sans Code") alone matches nothing.
pub(crate) fn wws_family_for_typographic_family(
    fontset: &IDWriteFontSet,
    typographic_family: &HSTRING,
) -> Option<HSTRING> {
    let property = DWRITE_FONT_PROPERTY {
        propertyId: DWRITE_FONT_PROPERTY_ID_TYPOGRAPHIC_FAMILY_NAME,
        propertyValue: PCWSTR(typographic_family.as_ptr()),
        localeName: PCWSTR::null(),
    };
    // SAFETY: `property` borrows `typographic_family`, which outlives the call.
    let fonts = unsafe { fontset.GetMatchingFonts2(&[property]).log_err()? };
    // SAFETY: `fonts` is a valid font set returned by DirectWrite.
    let families = unsafe {
        fonts
            .GetPropertyValues(DWRITE_FONT_PROPERTY_ID_WEIGHT_STRETCH_STYLE_FAMILY_NAME)
            .log_err()?
    };
    // SAFETY: `families` is a valid string list, and `name` has room for the
    // string and its null terminator.
    unsafe {
        if families.GetCount() == 0 {
            return None;
        }
        let len = families.GetStringLength(0).log_err()?;
        let mut name = vec![0u16; len as usize + 1];
        families.GetString(0, &mut name).log_err()?;
        Some(HSTRING::from_wide(&name[..len as usize]))
    }
}

pub(crate) fn font_face_to_font(font_face: &IDWriteFontFace3, locale: &HSTRING) -> Option<Font> {
    // SAFETY: `font_face` is a valid face, whose accessors take no caller-side
    // precondition and return owned values.
    let (family_names, weight, style) = unsafe {
        (
            font_face.GetFamilyNames(),
            font_face.GetWeight(),
            font_face.GetStyle(),
        )
    };
    let localized_family_name = family_names.log_err()?;
    let family_name = get_name(localized_family_name, locale).log_err()?;
    Some(Font {
        family: family_name.into(),
        features: FontFeatures::default(),
        weight: font_weight_from_dwrite(weight),
        style: font_style_from_dwrite(style),
        fallbacks: None,
    })
}

// https://learn.microsoft.com/en-us/windows/win32/api/dwrite/ne-dwrite-dwrite_font_feature_tag
pub(crate) fn apply_font_features(
    direct_write_features: &IDWriteTypography,
    features: &FontFeatures,
) -> Result<()> {
    let tag_values = features.tag_value_list();

    // All of these features are enabled by default by DirectWrite.
    // If you want to (and can) peek into the source of DirectWrite
    let mut feature_liga = make_direct_write_feature("liga", 1);
    let mut feature_clig = make_direct_write_feature("clig", 1);
    let mut feature_calt = make_direct_write_feature("calt", 1);

    for (tag, value) in tag_values {
        if tag.as_str() == "liga" && *value == 0 {
            feature_liga.parameter = 0;
            continue;
        }
        if tag.as_str() == "clig" && *value == 0 {
            feature_clig.parameter = 0;
            continue;
        }
        if tag.as_str() == "calt" && *value == 0 {
            feature_calt.parameter = 0;
            continue;
        }

        // SAFETY: `direct_write_features` is a typography object owned by the
        // caller, and the feature tag comes from `FontFeatures`.
        unsafe {
            direct_write_features.AddFontFeature(make_direct_write_feature(tag, *value))?;
        }
    }
    // SAFETY: as above; DirectWrite enables `liga`, `clig` and `calt` unless the
    // caller turns them off, so they are always added.
    unsafe {
        direct_write_features.AddFontFeature(feature_liga)?;
        direct_write_features.AddFontFeature(feature_clig)?;
        direct_write_features.AddFontFeature(feature_calt)?;
    }

    Ok(())
}

#[inline]
const fn make_direct_write_feature(feature_name: &str, parameter: u32) -> DWRITE_FONT_FEATURE {
    let tag = make_direct_write_tag(feature_name);
    DWRITE_FONT_FEATURE {
        nameTag: tag,
        parameter,
    }
}

#[inline]
const fn make_open_type_tag(tag_name: &str) -> u32 {
    let bytes = tag_name.as_bytes();
    debug_assert!(bytes.len() == 4);
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[inline]
const fn make_direct_write_tag(tag_name: &str) -> DWRITE_FONT_FEATURE_TAG {
    DWRITE_FONT_FEATURE_TAG(make_open_type_tag(tag_name))
}

#[inline]
pub(super) fn get_name(string: IDWriteLocalizedStrings, locale: &HSTRING) -> Result<String> {
    let mut locale_name_index = 0u32;
    let mut exists = BOOL(0);
    // SAFETY: `locale_name_index` and `exists` are locals this call writes, and
    // every locale name is a valid `PCWSTR`.
    unsafe { string.FindLocaleName(locale, &mut locale_name_index, &mut exists as _)? };
    if !exists.as_bool() {
        // SAFETY: as above, with the default locale name.
        unsafe {
            string.FindLocaleName(
                DEFAULT_LOCALE_NAME,
                &mut locale_name_index as _,
                &mut exists as _,
            )?
        };
        if !exists.as_bool() {
            // Some fonts are named only in the language they were made for, such as a Chinese
            // font with just a Traditional Chinese name. Take the first name they have.
            // SAFETY: `string` is a valid `IDWriteLocalizedStrings` owned by this function.
            let count = unsafe { string.GetCount() };
            anyhow::ensure!(count > 0, "No localised string for {locale:?}");
            locale_name_index = 0;
        }
    }

    // SAFETY: `locale_name_index` is an index into `string` and `name_vec` has
    // room for the string and its null terminator.
    let name_length = unsafe { string.GetStringLength(locale_name_index) }? as usize;
    let mut name_vec = vec![0u16; name_length + 1];
    // SAFETY: as above; DirectWrite writes at most `name_length` units.
    unsafe {
        string.GetString(locale_name_index, &mut name_vec)?;
    }

    Ok(String::from_utf16_lossy(&name_vec[..name_length]))
}

const DEFAULT_LOCALE_NAME: PCWSTR = windows::core::w!("en-US");
