//! The `.lolo` tokenizer lives in `orbital_core_base::lolo_lexer`, upstream of the parser and of the language renderer.

pub use orbital_core_base::lolo_lexer::{
    is_ident_continue, is_ident_start, is_sigil_continue, tokenize, tokenize_with_comments, LazyTokens, Token, TokenKind,
};
