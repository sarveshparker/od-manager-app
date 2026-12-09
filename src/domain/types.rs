use std::fmt;
use std::str::FromStr;

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal, $label:literal;)+ }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn as_str(&self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
            pub fn label(&self) -> &'static str {
                match self { $($name::$variant => $label),+ }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($text => Ok($name::$variant),)+
                    other => Err(format!("invalid {}: {other}", stringify!($name))),
                }
            }
        }
    };
}

text_enum!(Role {
    Student => "student", "Student";
    Advisor => "advisor", "Class Advisor";
    Hod => "hod", "HOD";
    Admin => "admin", "Admin";
});

text_enum!(OdType {
    Event => "event", "Event";
    Competition => "competition", "Competition";
    Sports => "sports", "Sports";
    Workshop => "workshop", "Workshop";
    Placement => "placement", "Placement";
    Other => "other", "Other";
});

text_enum!(Status {
    PendingAdvisor => "pending_advisor", "Pending Advisor";
    PendingHod => "pending_hod", "Pending HOD";
    Approved => "approved", "Approved";
    Rejected => "rejected", "Rejected";
    Cancelled => "cancelled", "Cancelled";
});

text_enum!(ApprovalAction {
    Approve => "approve", "Approved";
    Reject => "reject", "Rejected";
    Cancel => "cancel", "Cancelled";
});

text_enum!(AccountStatus {
    Pending => "pending", "Awaiting approval";
    Approved => "approved", "Approved";
    Rejected => "rejected", "Rejected";
});

text_enum!(Verdict {
    Recommend => "recommend", "Recommended";
    NotRecommend => "not_recommend", "Not recommended";
});

#[allow(clippy::derivable_impls)] // enum is macro-generated
impl Default for AccountStatus {
    fn default() -> Self {
        AccountStatus::Approved
    }
}

impl Status {
    /// Active means it still occupies the student's dates.
    pub fn is_active(&self) -> bool {
        !matches!(self, Status::Rejected | Status::Cancelled)
    }
    pub fn is_pending(&self) -> bool {
        matches!(self, Status::PendingAdvisor | Status::PendingHod)
    }
    /// Role whose decision is awaited, if any.
    pub fn approver_role(&self) -> Option<Role> {
        match self {
            Status::PendingAdvisor => Some(Role::Advisor),
            Status::PendingHod => Some(Role::Hod),
            _ => None,
        }
    }
}

impl OdType {
    pub fn requires_document(&self) -> bool {
        matches!(
            self,
            OdType::Competition | OdType::Placement | OdType::Workshop
        )
    }
}
