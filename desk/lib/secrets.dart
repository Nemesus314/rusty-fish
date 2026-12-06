// The secrets: the token of the bot, the Matrix account of the fish and one key
// per AI service.
//
// The window only shows whether they are stored. A value goes from the input
// field over standard input to the program and from there into the credential
// store of the system. It never comes back: there is no call that reads it out.
//
// Until 20 November 2026 there was exactly one AI key. Nemesus on the same day
// (translated from German): "The option to switch AIs in the profile should
// stay, though." Since then every service has its own key, and the dialog shows
// one line per service that the program names.
//
// Since 22 November 2026 the Matrix account of the fish is here too. It is not
// a secret that one pastes: one logs the fish in. The password goes, like every
// secret, over standard input to the program, is needed there once and not
// kept. Afterwards the credential store holds the access of this one device.
//
// Until 23 November 2026 all indicators of the title bar opened the same window
// with all secrets one below the other. Nemesus on that day (translated from
// German): "With all buttons: AI Keys, Bot Token and Matrix the same window
// comes up", and: "splitting the areas into buttons is definitely the right
// way." Since then every indicator opens its own part.

import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:material_ui/material_ui.dart';

import 'cli.dart';
import 'model.dart';

/// A line of the dialog.
class _Entry {
  const _Entry({
    required this.entry,
    required this.title,
    required this.forgetTitle,
    required this.forgetBody,
    this.note,
  });

  /// The name of the entry in the credential store.
  final String entry;
  final String title;
  final String forgetTitle;
  final String forgetBody;

  /// A sentence under the field, where it clears something up.
  final String? note;
}

/// Which part of the secrets the window shows: one per indicator of the title
/// bar.
enum SecretsPart {
  /// The token of the bot at Discord.
  discord('Discord'),

  /// The account of the fish at Matrix.
  matrix('Matrix'),

  /// One key per AI service.
  aiKeys('AI keys');

  const SecretsPart(this.title);

  /// The heading of the window.
  final String title;
}

class SecretsDialog extends StatefulWidget {
  const SecretsDialog({
    super.key,
    required this.part,
    required this.cli,
    required this.providers,
    required this.onChanged,
  });

  final SecretsPart part;

  final FishCli cli;

  /// The services the program names. Each gets a line.
  final List<Provider> providers;

  /// The overview behind it should show the new state at once.
  final Future<void> Function() onChanged;

  @override
  State<SecretsDialog> createState() => _SecretsDialogState();
}

class _SecretsDialogState extends State<SecretsDialog> {
  late final List<_Entry> _entries = [
    const _Entry(
      entry: botTokenEntry,
      title: botTokenLabel,
      forgetTitle: 'Forget the bot token?',
      forgetBody:
          'Without it the fish cannot connect to Discord. You can store it again any time.',
      note: 'From the Discord Developer Portal: your application, Bot, Reset Token.',
    ),
    for (final provider in widget.providers)
      _Entry(
        entry: provider.id,
        title: provider.label,
        forgetTitle: 'Forget the key for ${provider.label}?',
        forgetBody: provider.needsKey
            ? 'Without it, profiles that use ${provider.label} cannot translate. '
                  'You can store it again any time.'
            : 'Profiles that use ${provider.label} then run without a key. '
                  'You can store it again any time.',
        // A model of one's own on one's own computer often asks for no key.
        // That has to be stated, otherwise one looks for a key that does not
        // exist.
        note: provider.needsKey
            ? null
            : 'A key is optional here. Leave it out if your own model asks for none.',
      ),
  ];
  late final Map<String, TextEditingController> _fields = {
    for (final entry in _entries) entry.entry: TextEditingController(),
  };
  KeyStatus? _status;
  String? _error;
  bool _busy = false;

  final _matrixUser = TextEditingController();
  final _matrixPassword = TextEditingController();
  final _matrixRecovery = TextEditingController();

  /// Whether and as whom the fish is logged in at Matrix.
  MatrixStatus? _matrix;

  /// Whether the server is being asked about the device of the fish right now.
  bool _asking = false;

  /// The program does not know Matrix (an older version).
  bool _matrixUnknown = false;

  /// What the program noted after logging in or out.
  String? _matrixNote;

  /// What is to be said after the click on the link for the bot.
  String? _inviteNote;

  /// Puts the link into the clipboard with which this bot gets onto a server.
  ///
  /// Measured on 22 November 2026 in the first run with two fish: if everyone
  /// brings their own fish, the bot of the one must get onto the server of the
  /// other. Until then the link for that could only be put together by hand.
  Future<void> _copyInvite() async {
    String note;
    try {
      final link = await widget.cli.inviteLink();
      await Clipboard.setData(ClipboardData(text: link));
      note =
          'Link copied. Send it to whoever owns the server. '
          'They open it, choose the server and see the four rights before they agree.';
    } on CliException catch (e) {
      note = 'Cannot make the link: ${e.message}';
    }
    if (mounted) {
      setState(() => _inviteNote = note);
    }
  }

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    for (final field in _fields.values) {
      // What is still in the field should not lie around in memory.
      field.clear();
      field.dispose();
    }
    _matrixPassword.clear();
    _matrixPassword.dispose();
    _matrixRecovery.clear();
    _matrixRecovery.dispose();
    _matrixUser.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final status = await widget.cli.keyStatus();
      if (mounted) {
        setState(() => _status = status);
      }
    } on CliException catch (e) {
      if (mounted) {
        setState(() => _error = e.message);
      }
    }
    try {
      final matrix = await widget.cli.matrixStatus();
      if (mounted) {
        setState(() {
          _matrix = matrix;
          _matrixUnknown = false;
        });
      }
      // First what is stored here; that is immediate. Then, only in the window
      // of the account, the question to the server: it needs the network, and
      // the fields for logging in should not wait for it.
      if (matrix.loggedIn && widget.part == SecretsPart.matrix) {
        if (mounted) {
          setState(() => _asking = true);
        }
        try {
          final asked = await widget.cli.matrixStatus(ask: true);
          if (mounted) {
            setState(() => _matrix = asked);
          }
        } finally {
          if (mounted) {
            setState(() => _asking = false);
          }
        }
      }
    } on CliException {
      // An older program does not know the call. That is not a fault of the
      // window; the block says so in its place.
      if (mounted) {
        setState(() => _matrixUnknown = true);
      }
    }
  }

  /// What the program notes after logging in is in lines with "Note:".
  String? _notesOf(String said) {
    final notes = [
      for (final line in said.split('\n'))
        if (line.trim().startsWith('Note: ')) line.trim().substring('Note: '.length),
    ];
    return notes.isEmpty ? null : notes.join(' ');
  }

  Future<void> _matrixLogin() async {
    final user = _matrixUser.text.trim();
    // A password may end with a space; nothing is cut off.
    final password = _matrixPassword.text;
    if (user.isEmpty || password.isEmpty) {
      setState(() => _error = 'Enter the user ID of the fish and its password.');
      return;
    }
    final recovery = _matrixRecovery.text.trim();
    // The fields are emptied before anything else happens. After that, password
    // and recovery key are nowhere in the window any more.
    _matrixPassword.clear();
    _matrixRecovery.clear();
    _matrixNote = null;
    await _act(() async {
      _matrixNote = _notesOf(
        await widget.cli.matrixLogin(user, password, recovery: recovery),
      );
      _matrixUser.clear();
    });
  }

  Future<void> _matrixLogout() async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Log the fish out of Matrix?'),
        content: const Text(
          'Its device keys on this PC are removed. After a new login the fish is a new '
          'device: in encrypted rooms it cannot read what was written before.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Log out'),
          ),
        ],
      ),
    );
    if (sure == true) {
      _matrixNote = null;
      await _act(() async {
        _matrixNote = _notesOf(await widget.cli.matrixLogout());
      });
    }
  }

  Future<void> _act(Future<void> Function() action) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action();
    } on CliException catch (e) {
      _error = e.message;
    }
    await _load();
    await widget.onChanged();
    if (mounted) {
      setState(() => _busy = false);
    }
  }

  Future<void> _store(_Entry entry) async {
    final field = _fields[entry.entry]!;
    final value = field.text.trim();
    if (value.isEmpty) {
      setState(() => _error = 'Nothing entered, nothing stored.');
      return;
    }
    // The field is emptied before anything else happens. After that the value
    // is nowhere in the window any more.
    field.clear();
    await _act(() => widget.cli.setKey(entry.entry, value));
  }

  Future<void> _forget(_Entry entry) async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(entry.forgetTitle),
        content: Text(entry.forgetBody),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Forget it'),
          ),
        ],
      ),
    );
    if (sure == true) {
      await _act(() => widget.cli.forgetKey(entry.entry));
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final error = _error;
    return AlertDialog(
      title: Text(widget.part.title),
      content: SizedBox(
        // Room stays on the right for the scrollbar. Seen by Nemesus on 22
        // November 2026: without it the "Forget" buttons floated over the bar
        // as soon as the window scrolled.
        width: 644,
        child: SingleChildScrollView(
          padding: const EdgeInsets.only(right: 24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const Text(
                'Secrets go straight into the credential store of this system. '
                'This window only knows whether they are there and never shows them.',
              ),
              if (error != null)
                Padding(
                  padding: const EdgeInsets.only(top: 12),
                  child: Text(error, style: TextStyle(color: theme.colorScheme.error)),
                ),
              // The first entry is the token of the bot, the others are the
              // keys of the services.
              ...switch (widget.part) {
                SecretsPart.discord => [_block(_entries.first, theme)],
                SecretsPart.matrix => [_matrixBlock(theme)],
                SecretsPart.aiKeys => [
                  Padding(
                    padding: const EdgeInsets.only(top: 12),
                    child: Text('One key per service', style: theme.textTheme.titleSmall),
                  ),
                  for (final entry in _entries.skip(1)) _block(entry, theme),
                ],
              },
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Close'),
        ),
      ],
    );
  }

  /// The Matrix account of the fish: log in, or see as whom it is logged in,
  /// and log out.
  Widget _matrixBlock(ThemeData theme) {
    final status = _matrix;
    final loggedIn = _matrixUnknown ? null : status?.loggedIn;
    final String state;
    if (_matrixUnknown) {
      state = 'this program does not know Matrix';
    } else if (status == null) {
      state = 'checking';
    } else if (status.loggedIn) {
      state = 'logged in as ${status.user ?? 'the fish'}';
    } else {
      state = 'not logged in';
    }
    return Padding(
      key: const ValueKey('secret-row-matrix'),
      padding: const EdgeInsets.only(top: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Text('Matrix account', style: theme.textTheme.titleMedium),
              const SizedBox(width: 12),
              Flexible(
                child: Text(
                  state,
                  key: const ValueKey('matrix-state'),
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: loggedIn == true
                        ? theme.colorScheme.primary
                        : theme.colorScheme.onSurfaceVariant,
                  ),
                ),
              ),
            ],
          ),
          if (loggedIn == false)
            Row(
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                Expanded(
                  flex: 3,
                  child: TextField(
                    key: const ValueKey('matrix-user'),
                    controller: _matrixUser,
                    enableSuggestions: false,
                    autocorrect: false,
                    decoration: const InputDecoration(
                      labelText: 'User ID of the fish',
                      hintText: '@name:server',
                    ),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  flex: 2,
                  child: TextField(
                    key: const ValueKey('matrix-password'),
                    controller: _matrixPassword,
                    obscureText: true,
                    enableSuggestions: false,
                    autocorrect: false,
                    decoration: const InputDecoration(labelText: 'Its password'),
                  ),
                ),
                const SizedBox(width: 12),
                FilledButton(
                  key: const ValueKey('matrix-login'),
                  onPressed: _busy ? null : _matrixLogin,
                  child: const Text('Log in'),
                ),
                // The same space as next to the other lines, so that the fields
                // stand one below the other.
                const SizedBox(width: 116),
              ],
            ),
          // Wished for by Nemesus on 22 November 2026 (translated from German),
          // after a Matrix program had shown the device of the fish as
          // insecure: "it would be nice if the Fishbot were secure too".
          if (loggedIn == false)
            Padding(
              padding: const EdgeInsets.only(right: 116),
              child: TextField(
                key: const ValueKey('matrix-recovery'),
                controller: _matrixRecovery,
                obscureText: true,
                enableSuggestions: false,
                autocorrect: false,
                decoration: const InputDecoration(
                  labelText: 'Recovery key of the account (optional)',
                  helperText:
                      'Only if the account has one, from a Matrix app. It makes the fish a '
                      'verified device. Used once, not kept.',
                  helperMaxLines: 2,
                ),
              ),
            ),
          if (loggedIn == true) ?_deviceLine(theme, status),
          if (loggedIn == true)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: OutlinedButton(
                key: const ValueKey('matrix-logout'),
                onPressed: _busy ? null : _matrixLogout,
                child: const Text('Log out'),
              ),
            ),
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Text(
              'An ordinary Matrix account of its own for the fish, not yours. The password is '
              'used once to log in and is not kept; what is stored is the access of this one '
              'device. Switch the fish off before you log in or out.',
              style: theme.textTheme.bodySmall,
            ),
          ),
          if (_matrixNote case final note?)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text(note, style: theme.textTheme.bodySmall),
            ),
        ],
      ),
    );
  }

  /// What the server shows about the device of the fish, as a line with a sign.
  ///
  /// Nemesus on 23 November 2026 (translated from German), after he had logged
  /// the fish in with the recovery key: "A tick that the bot is authorised, as
  /// a permanent indicator, would be nice." The sentence after logging in is
  /// there only once; this line at every opening.
  Widget? _deviceLine(ThemeData theme, MatrixStatus? status) {
    final scheme = theme.colorScheme;
    final (IconData icon, Color color, String text) = switch (status?.device) {
      deviceVerified => (
        Icons.verified_outlined,
        scheme.primary,
        'Verified device of its account',
      ),
      deviceUnverified => (
        Icons.shield_outlined,
        scheme.onSurfaceVariant,
        'Not a verified device: some apps show a warning at the fish\'s messages. To change '
            'that, log out and log in with the recovery key of the account.',
      ),
      deviceRefused => (
        Icons.error_outline,
        scheme.error,
        'The Matrix server no longer accepts this access. Log out and log in again.',
      ),
      deviceUnknown => (
        Icons.help_outline,
        scheme.onSurfaceVariant,
        'Could not ask the Matrix server whether the device is verified'
            '${status?.deviceNote == null ? '' : ' (${status?.deviceNote})'}.',
      ),
      _ when _asking => (
        Icons.hourglass_empty,
        scheme.onSurfaceVariant,
        'Asking the Matrix server about the device',
      ),
      // An older program says nothing about this; then nothing is shown here
      // either.
      _ => (Icons.help_outline, scheme.onSurfaceVariant, ''),
    };
    if (text.isEmpty) {
      return null;
    }
    return Padding(
      key: const ValueKey('matrix-device'),
      padding: const EdgeInsets.only(top: 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Icon(icon, size: 18, color: color),
          const SizedBox(width: 8),
          Expanded(child: Text(text, style: TextStyle(color: color))),
        ],
      ),
    );
  }

  Widget _block(_Entry entry, ThemeData theme) {
    final status = _status;
    final stored = status?.has(entry.entry);
    return Padding(
      key: ValueKey('secret-row-${entry.entry}'),
      padding: const EdgeInsets.only(top: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Text(entry.title, style: theme.textTheme.titleMedium),
              const SizedBox(width: 12),
              Text(
                stored == null ? 'checking' : (stored ? 'stored' : 'not stored'),
                style: TextStyle(
                  color: stored == true
                      ? theme.colorScheme.primary
                      : theme.colorScheme.onSurfaceVariant,
                ),
              ),
            ],
          ),
          Row(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              Expanded(
                child: TextField(
                  key: ValueKey('secret-${entry.entry}'),
                  controller: _fields[entry.entry],
                  obscureText: true,
                  enableSuggestions: false,
                  autocorrect: false,
                  decoration: InputDecoration(
                    labelText: stored == true
                        ? 'Replace it with a new one'
                        : 'Paste it here',
                  ),
                ),
              ),
              const SizedBox(width: 12),
              FilledButton(
                key: ValueKey('store-${entry.entry}'),
                onPressed: _busy ? null : () => _store(entry),
                child: const Text('Store'),
              ),
              const SizedBox(width: 8),
              // The space stays taken even without a button, so that the fields
              // of all lines stand one below the other at the same width.
              // Looked at in the real window on 20 November 2026: at a width of
              // 84 points "Forget" wrapped onto two lines.
              SizedBox(
                width: 108,
                child: stored == true
                    ? OutlinedButton(
                        key: ValueKey('forget-${entry.entry}'),
                        onPressed: _busy ? null : () => _forget(entry),
                        child: const Text('Forget', softWrap: false),
                      )
                    : null,
              ),
            ],
          ),
          // The hint is under the line and not a helper text in the field. As
          // helper text it pushed the buttons next to it downwards, and the
          // lines with and without a hint looked different.
          if (entry.note != null)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text(entry.note!, style: theme.textTheme.bodySmall),
            ),
          // If the token is stored, the program knows the ID of the bot and can
          // name the link with which it gets onto a server. The link contains
          // no secret.
          if (entry.entry == botTokenEntry && stored == true) ...[
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton.icon(
                key: const ValueKey('copy-invite'),
                onPressed: _copyInvite,
                icon: const Icon(Icons.link, size: 18),
                label: const Text('Copy the link that brings this bot onto a server'),
              ),
            ),
            if (_inviteNote case final note?)
              Text(note, style: theme.textTheme.bodySmall),
          ],
        ],
      ),
    );
  }
}
