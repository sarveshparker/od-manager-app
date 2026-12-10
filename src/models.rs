use chrono::NaiveDate;
use serde::Serialize;
use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::postgres::{PgTypeInfo, PgValueRef};
use sqlx::{Decode, Encode, FromRow, Postgres, Type};

use crate::domain::{AccountStatus, ApprovalAction, OdType, Role, Status, Verdict};

/// Lets domain enums be stored as TEXT without the domain module knowing about sqlx.
macro_rules! sqlx_text_enum {
    ($t:ty) => {
        impl Type<Postgres> for $t {
            fn type_info() -> PgTypeInfo {
                <str as Type<Postgres>>::type_info()
            }
            fn compatible(ty: &PgTypeInfo) -> bool {
                <str as Type<Postgres>>::compatible(ty)
            }
        }
        impl Encode<'_, Postgres> for $t {
            fn encode_by_ref(
                &self,
                buf: &mut <Postgres as sqlx::Database>::ArgumentBuffer,
            ) -> Result<IsNull, BoxDynError> {
                <&str as Encode<Postgres>>::encode_by_ref(&self.as_str(), buf)
            }
        }
        impl<'r> Decode<'r, Postgres> for $t {
            fn decode(value: PgValueRef<'r>) -> Result<Self, BoxDynError> {
                let s = <&str as Decode<Postgres>>::decode(value)?;
                s.parse::<$t>().map_err(Into::into)
            }
        }
    };
}
sqlx_text_enum!(Role);
sqlx_text_enum!(OdType);
sqlx_text_enum!(Status);
sqlx_text_enum!(ApprovalAction);
sqlx_text_enum!(AccountStatus);
sqlx_text_enum!(Verdict);

#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub password_hash: String,
    pub role: Role,
    pub department_id: Option<i64>,
    pub is_active: bool,
    pub created_at: String,
    pub approval_status: AccountStatus,
    pub is_cr: bool,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Department {
    pub id: i64,
    pub name: String,
    pub hod_user_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Student {
    pub id: i64,
    pub user_id: i64,
    pub roll_no: String,
    pub department_id: i64,
    pub year: i64,
    pub section: String,
    pub advisor_user_id: Option<i64>,
    pub is_cr: bool,
}

/// A request joined with the student, department and approver info.
#[derive(Debug, Clone, FromRow)]
pub struct RequestView {
    pub id: i64,
    pub student_id: i64,
    pub od_type: OdType,
    pub event_name: Option<String>,
    pub reason: String,
    pub from_date: NaiveDate,
    pub to_date: NaiveDate,
    pub document_path: Option<String>,
    pub status: Status,
    pub current_approver_role: Option<Role>,
    pub created_at: String,
    pub updated_at: String,
    pub student_user_id: i64,
    pub student_name: String,
    pub roll_no: String,
    pub department_id: i64,
    pub department_name: String,
    pub year: i64,
    pub section: String,
    pub advisor_user_id: Option<i64>,
    pub hod_user_id: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ApprovalView {
    pub id: i64,
    pub request_id: i64,
    pub approver_user_id: i64,
    pub approver_name: String,
    pub approver_role: Role,
    pub action: ApprovalAction,
    pub comment: String,
    pub acted_at: String,
}

#[derive(Debug, Clone, FromRow)]
pub struct RecommendationView {
    pub cr_name: String,
    pub verdict: Verdict,
    pub comment: String,
    pub created_at: String,
}
