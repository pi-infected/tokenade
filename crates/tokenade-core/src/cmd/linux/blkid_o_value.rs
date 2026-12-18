//! `blkid_o_value` — blkid o value.
//!
//! Form-aware: keeps this command's specific detector, but folds its
//! output by detected shape — columnar table (surfaces problem rows),
//! key/value records (never cut mid-record), else head+tail (the final
//! outcome line is never decapitated). Replaces the blind head-slice.
crate::cmd::families::form_aware_command!(
    "blkid-o-value",
    50,
    5,
    |text: &str| text.lines().any(|l| { let t = l.trim(); t.contains('-') || matches!(t, "ext4"|"ext3"|"ext2"|"vfat"|"ntfs"|"btrfs"|"xfs"|"zfs"|"swap"|"iso9660"|"exfat"|"tmpfs"|"apfs") }),
    "ext4"
);
