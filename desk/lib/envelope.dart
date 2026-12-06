// Export and import: all profiles together with bot token and AI keys in one
// file with a password, for the move to another computer and as a backup.
//
// Nemesus on 25 November 2026 (translated from German), after "Share rooms" had
// brought only half a profile from the PC to Linux Mint: "The import / export
// function seems essential to me. We should tackle that right away." Decided by
// him on the same day: the buttons are called "Export…" and "Import…", the file
// ends in `.rustyfish`, the suggestion for its name carries the date, and the
// window asks with the dialog of the system where it should go ("Yes, with file
// dialog"). In the window there is only this one way; the export without
// secrets stays on the command line.
//
// The window only asks and shows what the program reports. What is in the file,
// how it is sealed, whether a password is sufficient and what is refused on
// reading is decided by the program (`rusty-fish envelope`).
//
// Named limit: the password is in two fields of this window until the call
// begins; then they are emptied. In the memory of the window nobody erases it
// specifically.

import 'package:file_selector/file_selector.dart' as system;
import 'package:material_ui/material_ui.dart';

import 'cli.dart';
import 'model.dart';

/// The ending that the suggestion for the name of the file carries.
const envelopeEnding = 'rustyfish';

/// From this length on the program accepts a password, counted in characters.
/// The window checks that only in order to say so before the dialog of the
/// system opens; it is the program that decides.
const envelopePasswordChars = 12;

/// The suggestion for the name of the file: with the date of the day at the
/// person's place, so that two envelopes can be told apart without opening
/// them.
String suggestedEnvelopeName(DateTime now) {
  String two(int n) => n.toString().padLeft(2, '0');
  return 'rusty-fish-${now.year}-${two(now.month)}-${two(now.day)}.$envelopeEnding';
}

/// The name under which the file is written. Whoever types a name without an
/// ending in the dialog gets that of the suggestion; another ending stays.
String envelopePath(String chosen) {
  final name = chosen.split(RegExp(r'[\\/]')).last;
  return name.contains('.') ? chosen : '$chosen.$envelopeEnding';
}

/// What a secret is called in the window: the token of the bot or the key of a
/// service. An entry that the list of services does not name is shown with its
/// name.
String secretLabel(String entry, List<Provider> providers) {
  if (entry == botTokenEntry) {
    return botTokenLabel;
  }
  for (final provider in providers) {
    if (provider.id == entry) {
      return '${provider.label} API key';
    }
  }
  return entry;
}

/// Asks the person for a file. A place of its own, so that the tests open no
/// dialog of the system.
abstract class FileChooser {
  /// Where to write, with [suggestedName] as the suggestion. `null` if the
  /// person cancels.
  Future<String?> saveAs(String suggestedName);

  /// Which file is read. `null` if the person cancels.
  Future<String?> open();
}

/// The dialog of the system.
class SystemFileChooser implements FileChooser {
  const SystemFileChooser();

  static const _types = [
    system.XTypeGroup(label: 'Rusty Fish export', extensions: [envelopeEnding]),
  ];

  @override
  Future<String?> saveAs(String suggestedName) async {
    final location = await system.getSaveLocation(
      acceptedTypeGroups: _types,
      suggestedName: suggestedName,
    );
    return location?.path;
  }

  @override
  Future<String?> open() async {
    // Without a filter on the ending: whoever has renamed the file should still
    // be able to choose it. Whether it is an envelope, the program says.
    final file = await system.openFile(
      acceptedTypeGroups: const [
        ..._types,
        system.XTypeGroup(label: 'All files'),
      ],
    );
    return file?.path;
  }
}

/// The window of "Export…". Closes with `true` if something was written.
class ExportDialog extends StatefulWidget {
  const ExportDialog({
    super.key,
    required this.cli,
    required this.files,
    required this.providers,
    required this.now,
  });

  final FishCli cli;
  final FileChooser files;
  final List<Provider> providers;

  /// The clock for the suggestion of the name.
  final DateTime Function() now;

  @override
  State<ExportDialog> createState() => _ExportDialogState();
}

class _ExportDialogState extends State<ExportDialog> {
  final _password = TextEditingController();
  final _again = TextEditingController();
  String? _error;
  bool _busy = false;
  EnvelopeWritten? _written;
  String? _path;

  @override
  void dispose() {
    _password.dispose();
    _again.dispose();
    super.dispose();
  }

  Future<void> _export() async {
    final password = _password.text;
    final again = _again.text;
    // Before the dialog of the system: whoever has already chosen a place there
    // should not learn afterwards that the password is not sufficient.
    if (password != again) {
      setState(() => _error = 'The two passwords differ.');
      return;
    }
    if (password.runes.length < envelopePasswordChars) {
      setState(() => _error = 'The password needs at least $envelopePasswordChars characters.');
      return;
    }
    setState(() {
      _error = null;
      _busy = true;
    });
    final chosen = await widget.files.saveAs(suggestedEnvelopeName(widget.now()));
    if (chosen == null) {
      if (mounted) {
        setState(() => _busy = false);
      }
      return;
    }
    final path = envelopePath(chosen);
    try {
      final written = await widget.cli.writeEnvelope(path, password, again);
      // Only now: if the writing fails, for example because the file already
      // exists, nobody has to type the password once more.
      _password.clear();
      _again.clear();
      if (mounted) {
        setState(() {
          _written = written;
          _path = path;
        });
      }
    } on CliException catch (e) {
      if (mounted) {
        setState(() => _error = e.message);
      }
    }
    if (mounted) {
      setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final written = _written;
    final error = _error;
    return AlertDialog(
      title: const Text('Export'),
      content: SizedBox(
        width: 620,
        child: SingleChildScrollView(
          padding: const EdgeInsets.only(right: 24),
          child: written != null
              ? _done(theme, written)
              : Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text(
                      'Writes everything into one file, locked with a password: all your '
                      'profiles, the bot token and the AI keys. For moving to another PC, or as '
                      'a copy to keep. It is for you alone: to let someone join a room with a '
                      'fish of their own, use "Share rooms" on a card.',
                    ),
                    const SizedBox(height: 8),
                    Text(
                      // Nemesus on 25 November 2026 (translated from German):
                      // "With the note that Matrix is not carried over, a small
                      // subordinate clause that gives the reason why not."
                      'Not in the file: the Matrix account of the fish, because its login is a '
                      'device with keys of its own, and one device cannot run in two places. Log '
                      'the fish in again where you import the file.',
                      style: theme.textTheme.bodySmall,
                    ),
                    const SizedBox(height: 16),
                    TextField(
                      key: const ValueKey('export-password'),
                      controller: _password,
                      obscureText: true,
                      enabled: !_busy,
                      onChanged: (_) => setState(() {}),
                      decoration: const InputDecoration(
                        labelText: 'Password for the file',
                        helperText: 'At least $envelopePasswordChars characters, of any kind.',
                        border: OutlineInputBorder(),
                      ),
                    ),
                    const SizedBox(height: 12),
                    TextField(
                      key: const ValueKey('export-password-again'),
                      controller: _again,
                      obscureText: true,
                      enabled: !_busy,
                      onChanged: (_) => setState(() {}),
                      decoration: const InputDecoration(
                        labelText: 'The same password once more',
                        border: OutlineInputBorder(),
                      ),
                    ),
                    const SizedBox(height: 12),
                    Text(
                      'Only the password opens the file, and nothing brings a forgotten one '
                      'back.',
                      style: theme.textTheme.bodySmall,
                    ),
                    if (error != null)
                      Padding(
                        padding: const EdgeInsets.only(top: 12),
                        child: Text(error, style: TextStyle(color: theme.colorScheme.error)),
                      ),
                  ],
                ),
        ),
      ),
      actions: written != null
          ? [
              FilledButton(
                onPressed: () => Navigator.of(context).pop(true),
                child: const Text('Close'),
              ),
            ]
          : [
              TextButton(
                onPressed: _busy ? null : () => Navigator.of(context).pop(false),
                child: const Text('Cancel'),
              ),
              FilledButton(
                key: const ValueKey('export-choose'),
                onPressed: _busy || _password.text.isEmpty || _again.text.isEmpty ? null : _export,
                child: const Text('Choose where to save…'),
              ),
            ],
    );
  }

  Widget _done(ThemeData theme, EnvelopeWritten written) {
    final profiles = written.profiles == 1 ? '1 profile' : '${written.profiles} profiles';
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('Written to $_path', style: theme.textTheme.titleSmall),
        const SizedBox(height: 8),
        Text('In it: $profiles'),
        for (final entry in written.secrets) Text('In it: ${secretLabel(entry, widget.providers)}'),
        const SizedBox(height: 12),
        const Text(
          'Keep the password where you will find it again. Without it the file cannot be '
          'opened, by nobody.',
        ),
        if (written.matrixLeftOut)
          const Padding(
            padding: EdgeInsets.only(top: 8),
            child: Text(
              'The Matrix account of the fish is not in it, because its login is a device with '
              'keys of its own, and one device cannot run in two places. Log the fish in again '
              'where you import the file, under "Matrix".',
            ),
          ),
        if (written.running)
          const Padding(
            padding: EdgeInsets.only(top: 8),
            child: Text(
              'The fish is on. What it learns from now on (who agreed, what was read) is not '
              'in the file: to move, switch it off first and export again.',
            ),
          ),
      ],
    );
  }
}

/// The window of "Import…". Closes with what was read in, or with `null` if
/// nothing happened.
class ImportDialog extends StatefulWidget {
  const ImportDialog({
    super.key,
    required this.cli,
    required this.files,
    required this.providers,
  });

  final FishCli cli;
  final FileChooser files;
  final List<Provider> providers;

  @override
  State<ImportDialog> createState() => _ImportDialogState();
}

class _ImportDialogState extends State<ImportDialog> {
  final _password = TextEditingController();
  String? _path;
  String? _error;
  bool _busy = false;
  EnvelopeRead? _read;

  @override
  void dispose() {
    _password.dispose();
    super.dispose();
  }

  Future<void> _choose() async {
    final chosen = await widget.files.open();
    if (chosen != null && mounted) {
      setState(() {
        _path = chosen;
        _error = null;
      });
    }
  }

  Future<void> _import() async {
    final path = _path;
    if (path == null) {
      return;
    }
    setState(() {
      _error = null;
      _busy = true;
    });
    try {
      final read = await widget.cli.readEnvelope(path, _password.text);
      _password.clear();
      if (mounted) {
        setState(() => _read = read);
      }
    } on CliException catch (e) {
      if (mounted) {
        setState(() => _error = e.message);
      }
    }
    if (mounted) {
      setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final read = _read;
    final error = _error;
    final path = _path;
    return AlertDialog(
      title: const Text('Import'),
      content: SizedBox(
        width: 620,
        child: SingleChildScrollView(
          padding: const EdgeInsets.only(right: 24),
          child: read != null
              ? _done(theme, read)
              : Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    const Text(
                      'Opens a file written with "Export…" and takes what it holds: profiles, '
                      'the bot token and the AI keys. Nothing that is here already is replaced: '
                      'a profile or a key of the same name is left as it is, and you are told.',
                    ),
                    const SizedBox(height: 16),
                    Row(
                      children: [
                        OutlinedButton(
                          key: const ValueKey('import-choose'),
                          onPressed: _busy ? null : _choose,
                          child: const Text('Choose file…'),
                        ),
                        const SizedBox(width: 12),
                        Expanded(
                          child: Text(
                            path ?? 'No file chosen yet.',
                            style: theme.textTheme.bodySmall,
                            overflow: TextOverflow.ellipsis,
                            maxLines: 2,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 16),
                    TextField(
                      key: const ValueKey('import-password'),
                      controller: _password,
                      obscureText: true,
                      enabled: !_busy,
                      onChanged: (_) => setState(() {}),
                      decoration: const InputDecoration(
                        labelText: 'Password of the file',
                        border: OutlineInputBorder(),
                      ),
                    ),
                    if (error != null)
                      Padding(
                        padding: const EdgeInsets.only(top: 12),
                        child: Text(error, style: TextStyle(color: theme.colorScheme.error)),
                      ),
                  ],
                ),
        ),
      ),
      actions: read != null
          ? [
              FilledButton(
                onPressed: () => Navigator.of(context).pop(read),
                child: const Text('Close'),
              ),
            ]
          : [
              TextButton(
                onPressed: _busy ? null : () => Navigator.of(context).pop(),
                child: const Text('Cancel'),
              ),
              FilledButton(
                key: const ValueKey('import-read'),
                onPressed: _busy || path == null || _password.text.isEmpty ? null : _import,
                child: const Text('Import'),
              ),
            ],
    );
  }

  Widget _done(ThemeData theme, EnvelopeRead read) {
    String label(String entry) => secretLabel(entry, widget.providers);
    final nothing =
        read.created.isEmpty &&
        read.stored.isEmpty &&
        read.same.isEmpty &&
        read.refused.isEmpty &&
        read.secretsRefused.isEmpty;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (read.created.isNotEmpty) Text('Profiles taken: ${read.created.join(', ')}'),
        for (final entry in read.stored) Text('Stored: ${label(entry)}'),
        for (final entry in read.same) Text('Here already, the same: ${label(entry)}'),
        if (nothing) const Text('The file held nothing to take.'),
        if (read.refused.isNotEmpty || read.secretsRefused.isNotEmpty) ...[
          const SizedBox(height: 12),
          Text('Left as it was', style: theme.textTheme.titleSmall),
          for (final refused in read.refused) Text('Profile ${refused.name}: ${refused.why}'),
          for (final refused in read.secretsRefused) Text('${label(refused.name)}: ${refused.why}'),
        ],
        const SizedBox(height: 12),
        const Text(
          'The Matrix account of the fish is never in the file, because its login is a device '
          'with keys of its own, and one device cannot run in two places. If a profile has a '
          'table at Matrix, log the fish in here under "Matrix".',
        ),
        const SizedBox(height: 8),
        const Text(
          'One bot runs in one place only. Switch the fish off where the file came from '
          'before you switch it on here, or everything is translated twice.',
        ),
      ],
    );
  }
}
