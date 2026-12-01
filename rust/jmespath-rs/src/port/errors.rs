//! The exceptions the package raises, by Python class, with `str(e)` as their text.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    ParseError,
    IncompleteExpressionError,
    LexerError,
    ArityError,
    VariadictArityError,
    JMESPathTypeError,
    EmptyExpressionError,
    UnknownFunctionError,
    TypeError,
    ValueError,
    AttributeError,
    OverflowError,
    JSONDecodeError,
    FileNotFoundError,
    IsADirectoryError,
    PermissionError,
    UnicodeDecodeError,
    KeyError,
    RuntimeError,
    UnicodeEncodeError,
}

#[derive(Clone, Debug)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
    /// A `LexerError`'s `lex_position` and `token_value`.
    pub lex_position: Option<usize>,
    pub token_value: Option<String>,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            lex_position: None,
            token_value: None,
        }
    }

    pub fn type_error(message: impl Into<String>) -> Self {
        Self::new(Kind::TypeError, message)
    }

    pub fn value_error(message: impl Into<String>) -> Self {
        Self::new(Kind::ValueError, message)
    }

    pub fn overflow(message: impl Into<String>) -> Self {
        Self::new(Kind::OverflowError, message)
    }

    /// `type(e).__name__`.
    pub fn class(&self) -> &'static str {
        match self.kind {
            Kind::ParseError => "ParseError",
            Kind::IncompleteExpressionError => "IncompleteExpressionError",
            Kind::LexerError => "LexerError",
            Kind::ArityError => "ArityError",
            Kind::VariadictArityError => "VariadictArityError",
            Kind::JMESPathTypeError => "JMESPathTypeError",
            Kind::EmptyExpressionError => "EmptyExpressionError",
            Kind::UnknownFunctionError => "UnknownFunctionError",
            Kind::TypeError => "TypeError",
            Kind::ValueError => "ValueError",
            Kind::AttributeError => "AttributeError",
            Kind::OverflowError => "OverflowError",
            Kind::JSONDecodeError => "JSONDecodeError",
            Kind::FileNotFoundError => "FileNotFoundError",
            Kind::IsADirectoryError => "IsADirectoryError",
            Kind::PermissionError => "PermissionError",
            Kind::UnicodeDecodeError => "UnicodeDecodeError",
            Kind::KeyError => "KeyError",
            Kind::RuntimeError => "RuntimeError",
            Kind::UnicodeEncodeError => "UnicodeEncodeError",
        }
    }

    /// The name a traceback's last line gives the class: built-ins bare, others with their module.
    pub fn qualified(&self) -> String {
        let module = match self.kind {
            Kind::ParseError
            | Kind::IncompleteExpressionError
            | Kind::LexerError
            | Kind::ArityError
            | Kind::VariadictArityError
            | Kind::JMESPathTypeError
            | Kind::EmptyExpressionError
            | Kind::UnknownFunctionError => Some("jmespath.exceptions"),
            Kind::JSONDecodeError => Some("json.decoder"),
            _ => None,
        };
        match module {
            Some(m) => format!("{m}.{}", self.class()),
            None => self.class().to_string(),
        }
    }

    /// `isinstance(e, ParseError)`: the lexer, incomplete-expression and arity errors are ones.
    pub fn is_parse_error(&self) -> bool {
        matches!(
            self.kind,
            Kind::ParseError
                | Kind::IncompleteExpressionError
                | Kind::LexerError
                | Kind::ArityError
                | Kind::VariadictArityError
        )
    }

    pub fn is_arity_error(&self) -> bool {
        matches!(self.kind, Kind::ArityError | Kind::VariadictArityError)
    }

    /// The bridge's error text: `Class: str(e)`.
    pub fn bridged(&self) -> String {
        format!("{}: {}", self.qualified(), self.message)
    }
}
