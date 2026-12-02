#![cfg(feature = "masks")]

use saola_kit::masks::{Mask, MaskExt, PiiMask, mask_all};
use serde::Serialize;

struct UserRecord {
    id: i64,
    username: String,
    email: String,
}

#[derive(Debug, PartialEq, Serialize)]
struct PublicUser {
    id: i64,
    username: String,
    masked_email: String,
}

struct PublicUserMask;

impl Mask<UserRecord> for PublicUserMask {
    type Output = PublicUser;

    fn mask(source: &UserRecord) -> Self::Output {
        PublicUser {
            id: source.id,
            username: source.username.clone(),
            masked_email: PiiMask::mask_email(&source.email),
        }
    }
}

#[test]
fn mask_and_pii_helpers_work() {
    let users = vec![
        UserRecord {
            id: 1,
            username: "alice".to_owned(),
            email: "alice@example.com".to_owned(),
        },
        UserRecord {
            id: 2,
            username: "bo".to_owned(),
            email: "bo@x.com".to_owned(),
        },
    ];

    let single = users[0].mask_with::<PublicUserMask>();
    assert_eq!(single.masked_email, "a***e@example.com");

    let all = mask_all::<_, PublicUserMask>(&users);
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].masked_email, "b*@x.com");

    assert_eq!(PiiMask::mask_phone("+84 912 345 678"), "+** *** **5 678");
    assert_eq!(PiiMask::mask_secret("sk_live_abcdef12"), "sk****12");
    assert_eq!(PiiMask::mask_secret("short"), "****");
}
