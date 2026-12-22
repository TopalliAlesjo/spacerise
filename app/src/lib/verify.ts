// Files "to verify": libraries and drivers that programs may need. The backend never cleans
// them, so the interface never offers to select or remove them.

/** Keep in step with `needs_verification` in core/src/inspect.rs. */
const VERIFY_FILE = /[^\\/]\.(?:dll|ocx|sys|drv|cpl)[. ]*$/i;

/** Whether a file (by name or path) is one Spacerise only shows, never cleans. */
export function needsVerify(file: string): boolean {
  return VERIFY_FILE.test(file);
}

/** Whether a text is a full path the file manager can show. The recycle bin on Windows and
 *  "Empty the trash (2 items)" are only names. */
export function isFullPath(text: string): boolean {
  return /^(?:\/|\\\\|[A-Za-z]:[\\/])/.test(text);
}
