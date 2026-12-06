/// What the window should open with when it is not the bare overview.
///
/// - `--edit NAME`: open the profile for editing right away
/// - `--edit NAME --at rooms` or `--at people`: open the form at this section
/// - `--new`: create a new profile
/// - `--secrets`: open the secrets
///
/// Meant for shortcuts, and so that every view of the real window can be looked
/// at without clicking. `--at` was added on 20 November 2026: the lower
/// sections of the form otherwise always lay below the visible area.
class StartRequest {
  const StartRequest.edit(String this.profile, {this.section})
    : newProfile = false,
      secrets = false;
  const StartRequest.newProfile()
    : profile = null,
      section = null,
      newProfile = true,
      secrets = false;
  const StartRequest.secrets()
    : profile = null,
      section = null,
      newProfile = false,
      secrets = true;

  final String? profile;

  /// The section of the form at which it should open.
  final String? section;
  final bool newProfile;
  final bool secrets;

  static StartRequest? fromArgs(List<String> args) {
    for (final (index, arg) in args.indexed) {
      if (arg == '--new') {
        return const StartRequest.newProfile();
      }
      if (arg == '--secrets') {
        return const StartRequest.secrets();
      }
      if (arg == '--edit' && index + 1 < args.length) {
        final at = args.indexOf('--at');
        return StartRequest.edit(
          args[index + 1],
          section: at >= 0 && at + 1 < args.length ? args[at + 1] : null,
        );
      }
    }
    return null;
  }
}
