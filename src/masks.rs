use serde::Serialize;

/// Typed response mask projecting a domain model into a public DTO.
pub trait Mask<T> {
    type Output: Serialize;

    fn mask(source: &T) -> Self::Output;
}

/// Extension trait for calling `.mask_with::<M>()` directly on models/values.
pub trait MaskExt: Sized {
    fn mask_with<M: Mask<Self>>(&self) -> M::Output {
        M::mask(self)
    }
}

impl<T> MaskExt for T {}

/// Projects a slice of domain models through mask `M`.
pub fn mask_all<T, M: Mask<T>>(items: &[T]) -> Vec<M::Output> {
    items.iter().map(M::mask).collect()
}

/// Helpers for masking personally identifiable information and secrets.
pub struct PiiMask;

impl PiiMask {
    pub fn mask_email(email: &str) -> String {
        let Some((local, domain)) = email.split_once('@') else {
            return Self::mask_secret(email);
        };
        let chars: Vec<char> = local.chars().collect();
        let masked_local = match chars.len() {
            0 => String::new(),
            1 => "*".to_owned(),
            2 => format!("{}*", chars[0]),
            n => format!("{}***{}", chars[0], chars[n - 1]),
        };
        format!("{masked_local}@{domain}")
    }

    pub fn mask_phone(phone: &str) -> String {
        let trimmed = phone.trim();
        let digit_count = trimmed.chars().filter(char::is_ascii_digit).count();
        if digit_count <= 4 {
            return trimmed
                .chars()
                .map(|c| if c.is_ascii_digit() { '*' } else { c })
                .collect();
        }
        let keep_from = digit_count - 4;
        let mut seen = 0usize;
        trimmed
            .chars()
            .map(|c| {
                if c.is_ascii_digit() {
                    let out = if seen < keep_from { '*' } else { c };
                    seen += 1;
                    out
                } else {
                    c
                }
            })
            .collect()
    }

    pub fn mask_secret(secret: &str) -> String {
        let chars: Vec<char> = secret.chars().collect();
        if chars.len() <= 6 {
            return "****".to_owned();
        }
        let prefix: String = chars[..2].iter().collect();
        let suffix: String = chars[chars.len() - 2..].iter().collect();
        format!("{prefix}****{suffix}")
    }
}
