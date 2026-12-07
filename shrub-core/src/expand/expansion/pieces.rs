//! The values that word expansion produces and the shapes they take.

use std::cmp::min;

use crate::expand::regex::RegexPiece;
use crate::patterns;

/// Describes what a parameter's expansion is a list of. Operators whose
/// behavior depends on that shape -- `${#x}` and `${x:offset:length}` today --
/// consult this to decide whether they address characters or elements, via the
/// methods below.
#[derive(Clone, Debug)]
pub(super) enum ExpansionShape {
    /// A single string; addressed by character.
    String,
    /// The elements of an indexed array, along with their subscripts in
    /// ascending order. The subscripts matter because bash addresses these
    /// by subscript rather than by position, which only makes a difference
    /// when the array is sparse.
    IndexedArray(Vec<u64>),
    /// Elements with no indices to address them by: an associative array, the
    /// positional parameters, or a generated list of names.
    ElementList,
    /// A scalar that was written `${x[@]}` or `${x[*]}`. bash counts it as a
    /// single element but slices it as a string.
    ScalarAsArray,
}

impl ExpansionShape {
    /// Returns whether `${x:offset:length}` rejects a negative length, which
    /// bash does for every real array form.
    pub(super) const fn is_array(&self) -> bool {
        matches!(self, Self::IndexedArray(_) | Self::ElementList)
    }

    /// Returns whether `${#x}` counts characters rather than elements.
    const fn counts_chars(&self) -> bool {
        matches!(self, Self::String)
    }

    /// Returns whether `${x:offset:length}` addresses characters rather than
    /// elements. bash slices a scalar as a string even when it was written
    /// `${x[@]}`, so this is not the same question as
    /// [`Self::counts_chars`].
    const fn slices_chars(&self) -> bool {
        matches!(self, Self::String | Self::ScalarAsArray)
    }

    /// Returns the size of the space that `${x:offset:length}` offsets live in,
    /// which a negative offset counts back from. For an indexed array that
    /// is subscript space, one past the highest subscript; a sparse array's
    /// is wider than its element count.
    pub(super) fn offset_space(&self, len: i64) -> i64 {
        match self {
            Self::IndexedArray(subscripts) => subscripts.last().map_or(0, |&last| {
                i64::try_from(last).unwrap_or(i64::MAX).saturating_add(1)
            }),
            Self::String | Self::ScalarAsArray | Self::ElementList => len,
        }
    }

    /// Returns the lowest offset that is out of range. bash validates the
    /// offset before it ever looks at the length, and yields an empty slice
    /// for anything at or past this point.
    pub(super) fn offset_limit(&self, len: i64) -> i64 {
        match self {
            // An offset of exactly the length is in range for a string, and for
            // elements addressed by position; it just selects an empty slice.
            Self::String | Self::ScalarAsArray | Self::ElementList => len + 1,
            // An indexed array runs out just past its highest subscript.
            Self::IndexedArray(_) => self.offset_space(len),
        }
    }

    /// Translates an in-range offset into a position in the element list. For
    /// an indexed array bash selects the first element whose subscript is
    /// at least the offset; the length then counts elements positionally
    /// from there.
    pub(super) fn offset_to_position(&self, offset: i64) -> i64 {
        match self {
            Self::IndexedArray(subscripts) => {
                let position =
                    subscripts.partition_point(|&s| i64::try_from(s).is_ok_and(|s| s < offset));
                i64::try_from(position).unwrap_or(i64::MAX)
            }
            Self::String | Self::ScalarAsArray | Self::ElementList => offset,
        }
    }
}

#[derive(Debug)]
pub(super) struct Expansion {
    pub(super) fields: Vec<WordField>,
    pub(super) concatenate: bool,
    pub(super) shape: ExpansionShape,
    pub(super) undefined: bool,
}

impl Default for Expansion {
    fn default() -> Self {
        Self {
            fields: vec![],
            concatenate: true,
            shape: ExpansionShape::String,
            undefined: false,
        }
    }
}

impl From<String> for Expansion {
    fn from(value: String) -> Self {
        Self {
            fields: vec![WordField::from(value)],
            ..Self::default()
        }
    }
}

impl From<ExpansionPiece> for Expansion {
    fn from(piece: ExpansionPiece) -> Self {
        Self {
            fields: vec![WordField::from(piece)],
            ..Self::default()
        }
    }
}

impl Expansion {
    pub(super) fn classify(&self) -> ParameterState {
        let non_empty = self
            .fields
            .iter()
            .any(|field| field.0.iter().any(|piece| !piece.as_str().is_empty()));

        if self.undefined {
            ParameterState::Undefined
        } else if non_empty {
            ParameterState::NonZeroLength
        } else if self.fields.is_empty() {
            // An array referenced via [@]/[*] that yields no fields (i.e. an
            // empty array) is treated as unset by bash for the +/-
            // conditional operators. This is distinct from a scalar
            // holding an empty string, which has a single (empty)
            // field and remains a defined empty string.
            ParameterState::Undefined
        } else {
            ParameterState::DefinedEmptyString
        }
    }

    pub(super) fn undefined() -> Self {
        Self {
            fields: vec![WordField::from(String::new())],
            concatenate: true,
            undefined: true,
            shape: ExpansionShape::String,
        }
    }

    /// Returns the length that `${#x}` reports.
    pub(super) fn polymorphic_len(&self) -> usize {
        if self.shape.counts_chars() { self.char_len() } else { self.fields.len() }
    }

    /// Returns the length that `${x:offset:length}` addresses.
    pub(super) fn slice_len(&self) -> usize {
        if self.shape.slices_chars() { self.char_len() } else { self.fields.len() }
    }

    fn char_len(&self) -> usize {
        self.fields.iter().fold(0, |acc, field| acc + field.len())
    }

    pub(super) fn polymorphic_subslice(&self, index: usize, end: usize) -> Self {
        let len = end - index;

        // If we're addressing elements, then interpret `index` and `end` as
        // indices into the elements.
        if self.shape.slices_chars() {
            // Otherwise, interpret `index` and `end` as indices into the string
            // contents.
            let mut fields = vec![];

            // Keep track of how far away the interesting data is from the
            // current read offset.
            let mut dist_to_slice = index;
            // Keep track of how many characters are left to be copied.
            let mut left = len;

            // Go through fields, copying the interesting parts.
            for field in &self.fields {
                let mut pieces = vec![];

                for piece in &field.0 {
                    // Stop once we've extracted enough characters.
                    if left == 0 {
                        break;
                    }

                    // Get the inner string of the piece, and figure out how
                    // many characters are in it; make sure
                    // to get the *character count*
                    // and not just call `.len()` to get the byte count.
                    let piece_str = piece.as_str();
                    let piece_char_count = piece_str.chars().count();

                    // If the interesting data isn't even in this piece yet,
                    // then continue until we find it.
                    if dist_to_slice >= piece_char_count {
                        dist_to_slice -= piece_char_count;
                        continue;
                    }

                    // Figure out how far into this piece we're interested in
                    // copying.
                    let desired_offset_into_this_piece = dist_to_slice;
                    // Figure out how many characters we're going to use from
                    // *this* piece.
                    let len_from_this_piece =
                        min(left, piece_char_count - desired_offset_into_this_piece);

                    let slice = |s: &str| -> String {
                        s.chars()
                            .skip(desired_offset_into_this_piece)
                            .take(len_from_this_piece)
                            .collect()
                    };
                    let new_piece = match piece {
                        ExpansionPiece::Unsplittable(s) => ExpansionPiece::Unsplittable(slice(s)),
                        ExpansionPiece::Splittable(s) => ExpansionPiece::Splittable(slice(s)),
                        ExpansionPiece::UnquotedLiteral(s) => {
                            ExpansionPiece::UnquotedLiteral(slice(s))
                        }
                        ExpansionPiece::EmptyListElement { has_following } => {
                            ExpansionPiece::EmptyListElement {
                                has_following: *has_following,
                            }
                        }
                    };

                    pieces.push(new_piece);

                    left -= len_from_this_piece;
                    dist_to_slice = 0;
                }

                if !pieces.is_empty() {
                    fields.push(WordField(pieces));
                }
            }

            Self {
                fields,
                concatenate: self.concatenate,
                undefined: self.undefined,
                shape: self.shape.clone(),
            }
        } else {
            let actual_len = min(len, self.fields.len() - index);
            let fields = self.fields[index..(index + actual_len)].to_vec();

            Self {
                fields,
                concatenate: self.concatenate,
                undefined: self.undefined,
                shape: self.shape.clone(),
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct WordField(pub(super) Vec<ExpansionPiece>);

impl WordField {
    pub(crate) const fn new() -> Self {
        Self(vec![])
    }

    pub(crate) fn len(&self) -> usize {
        self.0.iter().fold(0, |acc, piece| acc + piece.len())
    }
}

impl From<WordField> for String {
    fn from(field: WordField) -> Self {
        field.0.into_iter().map(Self::from).collect()
    }
}

impl From<WordField> for patterns::Pattern {
    fn from(value: WordField) -> Self {
        let pieces: Vec<_> = value
            .0
            .into_iter()
            .map(patterns::PatternPiece::from)
            .collect();

        Self::from(pieces)
    }
}

impl From<ExpansionPiece> for WordField {
    fn from(piece: ExpansionPiece) -> Self {
        Self(vec![piece])
    }
}

impl From<String> for WordField {
    fn from(value: String) -> Self {
        Self(vec![ExpansionPiece::Splittable(value)])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum ExpansionPiece {
    /// Quoted text: never field-split, never treated as a pattern.
    Unsplittable(String),
    /// The unquoted result of a parameter expansion, command substitution or
    /// arithmetic expansion: field-split on IFS, then treated as a pattern.
    Splittable(String),
    /// Unquoted literal text of the word itself: never field-split (bash only
    /// splits the results of expansions), but still treated as a pattern.
    UnquotedLiteral(String),
    /// An empty element of an unquoted array or positional-parameter expansion.
    EmptyListElement {
        /// Whether another element follows in the same list expansion.
        has_following: bool,
    },
}

impl From<ExpansionPiece> for String {
    fn from(piece: ExpansionPiece) -> Self {
        match piece {
            ExpansionPiece::Unsplittable(s)
            | ExpansionPiece::Splittable(s)
            | ExpansionPiece::UnquotedLiteral(s) => s,
            ExpansionPiece::EmptyListElement { has_following: _ } => Self::new(),
        }
    }
}

impl From<ExpansionPiece> for patterns::PatternPiece {
    fn from(piece: ExpansionPiece) -> Self {
        match piece {
            ExpansionPiece::Unsplittable(s) => Self::Literal(s),
            ExpansionPiece::Splittable(s) | ExpansionPiece::UnquotedLiteral(s) => Self::Pattern(s),
            ExpansionPiece::EmptyListElement { has_following: _ } => Self::Literal(String::new()),
        }
    }
}

impl From<ExpansionPiece> for RegexPiece {
    fn from(piece: ExpansionPiece) -> Self {
        match piece {
            ExpansionPiece::Unsplittable(s) => Self::Literal(s),
            ExpansionPiece::Splittable(s) | ExpansionPiece::UnquotedLiteral(s) => Self::Pattern(s),
            ExpansionPiece::EmptyListElement { has_following: _ } => Self::Literal(String::new()),
        }
    }
}

impl ExpansionPiece {
    pub(super) const fn as_str(&self) -> &str {
        match self {
            Self::Unsplittable(s) | Self::Splittable(s) | Self::UnquotedLiteral(s) => s.as_str(),
            Self::EmptyListElement { has_following: _ } => "",
        }
    }

    const fn len(&self) -> usize {
        self.as_str().len()
    }

    pub(super) fn make_unsplittable(self) -> Self {
        match self {
            Self::Unsplittable(_) => self,
            Self::Splittable(s) | Self::UnquotedLiteral(s) => Self::Unsplittable(s),
            Self::EmptyListElement { has_following: _ } => Self::Unsplittable(String::new()),
        }
    }
}

pub(super) enum ParameterState {
    Undefined,
    DefinedEmptyString,
    NonZeroLength,
}
