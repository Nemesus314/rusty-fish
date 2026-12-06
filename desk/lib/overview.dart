// The overview: one card per profile. It shows which chat a profile goes into
// and who it is meant for. One switch for all profiles starts and stops the fish.

import 'dart:async';
import 'dart:ui' show AppExitResponse;

import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:material_ui/material_ui.dart';

import 'about.dart';
import 'cli.dart';
import 'desk_state.dart';
import 'editor.dart';
import 'envelope.dart';
import 'log_file.dart';
import 'model.dart';
import 'report.dart';
import 'secrets.dart';
import 'share.dart';
import 'start.dart';
import 'theme_choice.dart';
import 'trash.dart';

/// What the hint about the awake computer says.
///
/// Under Windows the fish asks the system not to go to sleep by itself; on
/// other systems it does not (`rusty-fish/src/awake.rs`). Until 25 November
/// 2026 the hint said everywhere that the fish keeps Windows awake. Nemesus on
/// that day (translated from German), when the window ran under Linux for the
/// first time: "Make the text honest". Measured in the Linux Mint 22.3 of his
/// virtual machine: the fish reports no keeping awake there, and Mint on mains
/// power does not go to sleep by itself in the default setting (setting 0,
/// "never").
String awakeHint({required bool keepsAwake}) {
  final sleep = keepsAwake
      ? 'While the fish is on, it keeps Windows from going to sleep by itself.'
      : 'On this system the fish does not keep the PC awake: if it goes to sleep '
            'by itself, switch that off in the power settings.';
  return 'Writing from a phone works too, through the Discord app, as long '
      'as this PC stays on and awake. $sleep Closing a laptop lid '
      'still stops it. A screen that turns off is fine.';
}

class OverviewPage extends StatefulWidget {
  const OverviewPage({
    super.key,
    required this.cli,
    required this.refreshEvery,
    required this.today,
    this.now,
    this.openLog,
    this.startWith,
    this.theme,
    this.keepsAwake = true,
    this.files = const SystemFileChooser(),
  });

  /// Asks for the place of a file, for "Export…" and "Import…". If not given,
  /// with the dialog of the system.
  final FileChooser files;

  /// The choice between light and dark. If not given, there is no switch.
  final ThemeChoice? theme;

  /// Whether the fish keeps the computer awake on this system; see [awakeHint].
  final bool keepsAwake;

  final FishCli cli;
  final Duration? refreshEvery;
  final String Function() today;

  /// The clock for the timestamps in the log. If not given, that of the
  /// computer.
  final DateTime Function()? now;

  /// Opens the log file of a profile. If not given, there is none.
  final OpenLog Function(String profilesDir, String profile)? openLog;
  final StartRequest? startWith;

  @override
  State<OverviewPage> createState() => _OverviewPageState();
}

class _OverviewPageState extends State<OverviewPage> {
  late final DeskState _state = DeskState(
    widget.cli,
    now: widget.now,
    openLog: widget.openLog,
  );
  late final AppLifecycleListener _lifecycle;
  Timer? _timer;

  @override
  void initState() {
    super.initState();
    unawaited(_state.refresh().then((_) => _openStartRequest()));
    final every = widget.refreshEvery;
    if (every != null) {
      // The usage and the state "running" change without anyone clicking here.
      // That is why the overview asks at an interval.
      _timer = Timer.periodic(every, (_) => unawaited(_state.refresh()));
    }
    // If the window is closed, the fish is ended. Windows does not end child
    // processes by itself; without this it would keep running invisibly.
    _lifecycle = AppLifecycleListener(
      onExitRequested: () async {
        await _state.stopAndWait();
        return AppExitResponse.exit;
      },
    );
  }

  @override
  void dispose() {
    _timer?.cancel();
    _lifecycle.dispose();
    _state.dispose();
    super.dispose();
  }

  /// Once, after the first loading: open the view the window was meant to open
  /// with.
  Future<void> _openStartRequest() async {
    final request = widget.startWith;
    if (request == null || !mounted) {
      return;
    }
    final profile = request.profile;
    if (profile != null) {
      await _edit(profile, scrollTo: request.section);
    } else if (request.newProfile) {
      await _openEditor(ProfileDoc.blank(), isNew: true);
    } else if (request.secrets) {
      await _secrets(SecretsPart.aiKeys);
    }
  }

  /// Puts the rooms of a profile into the clipboard as text.
  Future<void> _shareRooms(ProfileEntry entry) async {
    final doc = entry.doc;
    if (doc == null) {
      return;
    }
    await Clipboard.setData(ClipboardData(text: shareRoomsText(doc)));
    _say(
      'Rooms copied. The text holds the channels or rooms, the user ids and the names from '
      'this profile. No key, no token, nothing about your AI.',
    );
  }

  /// Puts status and log of a profile into the clipboard as text, for an AI
  /// that helps with finding the fault.
  Future<void> _copyForAi(
    ProfileEntry entry,
    String status, {
    required bool withPeople,
  }) async {
    final doc = entry.doc;
    final text = reportForAi(
      entry: entry,
      status: status,
      log: _state.logOf(entry.name),
      runError: _state.runErrorOf(entry.name),
      service: doc == null ? null : _state.providerOf(doc.provider).label,
      withPeople: withPeople,
    );
    await Clipboard.setData(ClipboardData(text: text));
    _say(
      withPeople
          ? 'Copied with the full profile: it holds the names you give people and their user '
                'ids. No key, no token, no message text.'
          : 'Copied: status, rooms and log of this profile. No people, no key, no token, no '
                'message text.',
    );
  }

  /// Puts the log of a profile into the clipboard, line by line the way it is
  /// shown on the card.
  ///
  /// Nemesus on 23 November 2026 (translated from German): "When you unfold the
  /// logs, there should also be a button there to copy the logs."
  Future<void> _copyLog(String name) async {
    final lines = _state.logOf(name);
    await Clipboard.setData(ClipboardData(text: lines.join('\n')));
    _say(
      'Log copied: ${lines.length} ${lines.length == 1 ? 'line' : 'lines'}, as shown. The fish '
      'writes ids and reasons, never the text of a message.',
    );
  }

  void _say(String message) {
    if (!mounted) {
      return;
    }
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(message)));
  }

  Set<String> get _names => {
    for (final entry in _state.list?.profiles ?? const <ProfileEntry>[]) entry.name,
  };

  Future<void> _openEditor(ProfileDoc doc, {required bool isNew, String? scrollTo}) async {
    final saved = await Navigator.of(context).push<bool>(
      MaterialPageRoute(
        builder: (_) => ProfileEditorPage(
          cli: widget.cli,
          initial: doc,
          isNew: isNew,
          existingNames: _names,
          providers: _state.providers,
          providersListed: _state.providersListed,
          languages: _state.languages,
          scrollTo: scrollTo,
        ),
      ),
    );
    if (saved == true) {
      final before = _names.toSet();
      await _state.refresh();
      // If the fish is on, it takes up the saved profile anew right away: a
      // changed one is reloaded, a new one is added. The others keep running
      // undisturbed meanwhile.
      if (isNew) {
        _names.toSet().difference(before).forEach(_state.saved);
      } else {
        _state.saved(doc.name);
      }
    }
  }

  Future<void> _edit(String name, {String? scrollTo}) async {
    try {
      final doc = await widget.cli.showProfile(name);
      await _openEditor(doc, isNew: false, scrollTo: scrollTo);
    } on CliException catch (e) {
      _say(e.message);
    }
  }

  Future<void> _duplicate(String name) async {
    try {
      final doc = await widget.cli.showProfile(name);
      // The first free name, so that the copy replaces no existing profile.
      final taken = _names;
      var copy = '$name-copy';
      for (var n = 2; taken.contains(copy); n++) {
        copy = '$name-copy-$n';
      }
      await _openEditor(doc.renamed(copy), isNew: true);
    } on CliException catch (e) {
      _say(e.message);
    }
  }

  Future<void> _delete(String name) async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('Delete $name?'),
        content: const Text(
          'The profile is moved to the trash of rusty-fish. It is not erased: under "Trash" '
          'you can put it back, or erase it for good.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Move to trash'),
          ),
        ],
      ),
    );
    if (sure != true) {
      return;
    }
    try {
      await widget.cli.deleteProfile(name);
    } on CliException catch (e) {
      _say(e.message);
    }
    await _state.refresh();
  }

  /// Opens the trash. What is put back there appears as a card again
  /// afterwards; if the fish is on, it takes it up right away.
  Future<void> _openTrash() async {
    final restored = await showDialog<List<String>>(
      context: context,
      builder: (_) => TrashDialog(cli: widget.cli, existingNames: _names),
    );
    await _state.refresh();
    for (final name in restored ?? const <String>[]) {
      _state.saved(name);
    }
  }

  /// "Export…": all profiles together with bot token and AI keys into one file
  /// with a password. Changes nothing here.
  Future<void> _export() async {
    await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (_) => ExportDialog(
        cli: widget.cli,
        files: widget.files,
        providers: _state.providers,
        now: widget.now ?? DateTime.now,
      ),
    );
  }

  /// "Import…": read in such a file. What is added appears as a card
  /// afterwards; if the fish is on, it takes it up right away, as after putting
  /// back from the trash.
  Future<void> _import() async {
    final read = await showDialog<EnvelopeRead>(
      context: context,
      barrierDismissible: false,
      builder: (_) => ImportDialog(
        cli: widget.cli,
        files: widget.files,
        providers: _state.providers,
      ),
    );
    await _state.refresh();
    for (final name in read?.created ?? const <String>[]) {
      _state.saved(name);
    }
  }

  /// Puts the description of the program into the clipboard. Whoever gives it
  /// to an AI they trust can have the setup explained to them.
  Future<void> _copyGuide() async {
    try {
      final text = await widget.cli.guide();
      await Clipboard.setData(ClipboardData(text: text));
      _say('Guide copied. Paste it into a chat with an AI assistant you trust.');
    } on CliException catch (e) {
      _say('Cannot copy the guide: ${e.message}');
    }
  }

  Future<void> _secrets(SecretsPart part) async {
    await showDialog<void>(
      context: context,
      builder: (_) => SecretsDialog(
        part: part,
        cli: widget.cli,
        providers: _state.providers,
        onChanged: _state.refresh,
      ),
    );
    if (part == SecretsPart.matrix) {
      _state.askDeviceAgain();
    }
    await _state.refresh();
  }

  /// The services that do not answer without a key. A model of one's own does
  /// not count, otherwise it would permanently say "one is missing" there.
  List<Provider> get _needingKey => [
    for (final provider in _state.providers)
      if (provider.needsKey) provider,
  ];

  /// Is there a valid profile at the Matrix door? Only then is something
  /// missing as long as the fish is not logged in there.
  bool _usesMatrix(ProfileList? list) => [
    for (final entry in list?.profiles ?? const <ProfileEntry>[])
      if (entry.doc?.doors.contains(matrixDoor) ?? false) entry,
  ].isNotEmpty;

  /// "AI keys: 1 of 4 stored". Since every service has its own key, not every
  /// one fits into the title bar individually any more.
  String _aiKeysText(KeyStatus? keys) {
    if (keys == null) {
      return 'AI keys: checking';
    }
    final needing = _needingKey;
    final stored = needing.where((provider) => keys.has(provider.id)).length;
    return 'AI keys: $stored of ${needing.length} stored';
  }

  /// It is in order when every valid profile has the key its service needs.
  /// That other services have none is no defect.
  bool? _aiKeysGood(KeyStatus? keys, ProfileList? list) {
    if (keys == null || list == null) {
      return null;
    }
    final used = [
      for (final entry in list.profiles)
        if (entry.doc != null) _state.providerOf(entry.doc!.provider),
    ];
    if (used.isEmpty) {
      // No profile yet: then what counts is whether any key is stored at all.
      return _needingKey.any((provider) => keys.has(provider.id));
    }
    return used.every((provider) => !provider.needsKey || keys.has(provider.id));
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: _state,
      builder: (context, _) {
        final theme = Theme.of(context);
        final list = _state.list;
        final keys = _state.keys;
        final loadError = _state.loadError;
        final providersError = _state.providersError;
        return Scaffold(
          appBar: AppBar(
            title: const Text('Rusty Fish'),
            actions: [
              // What the program is built for and who built it.
              Padding(
                padding: const EdgeInsets.only(right: 4),
                child: TextButton.icon(
                  key: const ValueKey('about'),
                  onPressed: () => showAbout(context),
                  icon: const Icon(Icons.info_outline, size: 18),
                  label: const Text('About'),
                ),
              ),
              Padding(
                padding: const EdgeInsets.only(right: 16),
                child: Tooltip(
                  message:
                      'Copies a description of Rusty Fish. An AI assistant can '
                      'use it to explain the setup in any language.',
                  child: TextButton.icon(
                    key: const ValueKey('copy-guide'),
                    onPressed: _copyGuide,
                    icon: const Icon(Icons.copy, size: 18),
                    label: const Text('Copy guide for an AI'),
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.only(right: 8),
                child: _SecretIndicator(
                  key: const ValueKey('chip-ai-keys'),
                  text: _aiKeysText(keys),
                  good: _aiKeysGood(keys, list),
                  onPressed: () => _secrets(SecretsPart.aiKeys),
                ),
              ),
              Padding(
                padding: const EdgeInsets.only(right: 8),
                child: _SecretIndicator(
                  key: const ValueKey('chip-bot-token'),
                  text: '$discordChipLabel: ${keys == null ? 'checking' : (keys.discord ? 'stored' : 'not stored')}',
                  good: keys?.discord,
                  onPressed: () => _secrets(SecretsPart.discord),
                ),
              ),
              // The Matrix account of the fish. Since every indicator opens its
              // own window (23 November 2026), this one is always there: it is
              // the way to logging in. As long as nobody uses Matrix, it is
              // short and nothing is missing; it turns red only when a profile
              // is at the Matrix door and the fish is not logged in there.
              // Measured on 22 November 2026: with the long version for
              // everyone, the width of the title bar was not enough in the
              // test.
              Padding(
                padding: const EdgeInsets.only(right: 8),
                child: _SecretIndicator(
                  key: const ValueKey('chip-matrix'),
                  // The tick for the account having countersigned the device of
                  // the fish (Nemesus, 23 November 2026): "verified" instead of
                  // "logged in". If the server no longer accepts the access,
                  // that is stated here too, instead of a false tick.
                  text: switch (keys) {
                    null => 'Matrix',
                    final keys when keys.matrix => switch (_state.matrixDevice) {
                      deviceVerified => 'Matrix: verified',
                      deviceRefused => 'Matrix: refused',
                      _ => 'Matrix: logged in',
                    },
                    _ when _usesMatrix(list) => 'Matrix: not logged in',
                    _ => 'Matrix',
                  },
                  good: switch (keys) {
                    null => null,
                    final keys when keys.matrix => _state.matrixDevice != deviceRefused,
                    _ when _usesMatrix(list) => false,
                    _ => null,
                  },
                  verified: keys?.matrix == true && _state.matrixDevice == deviceVerified,
                  onPressed: () => _secrets(SecretsPart.matrix),
                ),
              ),
              // Light or dark. The sign shows where the click leads.
              if (widget.theme case final choice?)
                Builder(
                  builder: (context) {
                    final dark = Theme.of(context).brightness == Brightness.dark;
                    return IconButton(
                      key: const ValueKey('toggle-theme'),
                      tooltip: dark ? 'Switch to light' : 'Switch to dark',
                      onPressed: () => choice.toggle(Theme.of(context).brightness),
                      icon: Icon(dark ? Icons.light_mode : Icons.dark_mode),
                    );
                  },
                ),
              const SizedBox(width: 8),
            ],
          ),
          body: Padding(
            padding: const EdgeInsets.fromLTRB(24, 8, 24, 0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          // Whoever writes on the move through the Discord app
                          // needs an awake computer at home. That a sleeping PC
                          // stops the fish cannot otherwise be seen from the
                          // window.
                          Tooltip(
                            message: awakeHint(keepsAwake: widget.keepsAwake),
                            child: const Text(
                              'The fish runs while this window is open and this PC is awake.',
                            ),
                          ),
                          if (list != null)
                            Text(
                              'Profiles are kept in ${list.dir}',
                              style: theme.textTheme.bodySmall,
                            ),
                        ],
                      ),
                    ),
                    _FishSwitch(state: _state),
                    const SizedBox(width: 12),
                    FilledButton.tonalIcon(
                      onPressed: () => _openEditor(ProfileDoc.blank(), isNew: true),
                      icon: const Icon(Icons.add),
                      label: const Text('New profile'),
                    ),
                    const SizedBox(width: 4),
                    // The trash: put deleted profiles back or erase them for
                    // good.
                    TextButton.icon(
                      key: const ValueKey('open-trash'),
                      onPressed: _openTrash,
                      icon: const Icon(Icons.delete_outline, size: 18),
                      label: const Text('Trash'),
                    ),
                    // Everything into one file with a password, and back in
                    // from such a file: for the move and as a backup.
                    TextButton.icon(
                      key: const ValueKey('open-export'),
                      onPressed: _export,
                      icon: const Icon(Icons.upload_file_outlined, size: 18),
                      label: const Text('Export…'),
                    ),
                    TextButton.icon(
                      key: const ValueKey('open-import'),
                      onPressed: _import,
                      icon: const Icon(Icons.file_open_outlined, size: 18),
                      label: const Text('Import…'),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                // What concerns the whole fish is here and not on a card: why
                // it did not come on or went off by itself.
                if (_state.fishError case final why?)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 12),
                    child: _ErrorBox(text: why),
                  ),
                if (loadError != null) _ErrorBox(text: loadError),
                // An older program does not know the selection of the service
                // yet. The window stays usable and says what the program
                // reported about it.
                if (providersError != null)
                  _ErrorBox(
                    key: const ValueKey('providers-error'),
                    // The message of the program word for word, only without
                    // its blank lines: looked at in the real window, it
                    // otherwise took up a quarter of the overview.
                    text:
                        'This rusty-fish cannot list its AI services, so only '
                        '${fallbackProviders.first.label} can be chosen. It said:\n'
                        '${providersError.split('\n').where((line) => line.trim().isNotEmpty).join('\n')}',
                  ),
                Expanded(
                  child: list == null
                      ? const SizedBox.shrink()
                      : list.profiles.isEmpty
                      ? const Center(
                          child: Text('No profile yet. Create the first one.'),
                        )
                      : ListView(
                          padding: const EdgeInsets.only(bottom: 24),
                          children: [
                            for (final entry in list.profiles)
                              _ProfileCard(
                                entry: entry,
                                state: _state,
                                today: widget.today(),
                                onSecrets: () => _secrets(SecretsPart.aiKeys),
                                onEdit: () => _edit(entry.name),
                                onDuplicate: () => _duplicate(entry.name),
                                onShare: () => _shareRooms(entry),
                                onCopyForAi: (status, {required withPeople}) =>
                                    _copyForAi(entry, status, withPeople: withPeople),
                                onCopyLog: () => _copyLog(entry.name),
                                onDelete: () => _delete(entry.name),
                              ),
                          ],
                        ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }
}

/// "Discord: stored". Shows only whether a secret is stored, never the value.
class _SecretIndicator extends StatelessWidget {
  const _SecretIndicator({
    super.key,
    required this.text,
    required this.good,
    required this.onPressed,
    this.verified = false,
  });

  final String text;

  /// More than "there": confirmed from another side. Then the seal with a tick
  /// is shown instead of the circle with a tick.
  final bool verified;

  /// Whether everything that is needed is there. If not given, the check is
  /// still running, or nothing is needed: then nothing is missing either.
  final bool? good;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return ActionChip(
      avatar: Icon(
        switch (good) {
          true when verified => Icons.verified_outlined,
          true => Icons.check_circle_outline,
          false => Icons.error_outline,
          null => Icons.radio_button_unchecked,
        },
        size: 18,
        color: switch (good) {
          true => scheme.primary,
          false => scheme.error,
          null => scheme.onSurfaceVariant,
        },
      ),
      label: Text(text),
      onPressed: onPressed,
    );
  }
}

class _ErrorBox extends StatelessWidget {
  const _ErrorBox({super.key, required this.text, this.mono = false});

  final String text;

  /// For reasons that the program sets with lines and pointers (for example
  /// when reading a profile file). In a font with fixed widths the pointer
  /// points to the right place.
  final bool mono;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      width: double.infinity,
      margin: const EdgeInsets.only(bottom: 12),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.errorContainer,
        borderRadius: BorderRadius.circular(8),
      ),
      child: SelectionArea(
        child: Text(
          text.trimRight(),
          style: TextStyle(
            color: scheme.onErrorContainer,
            fontFamily: mono ? 'Consolas' : null,
          ),
        ),
      ),
    );
  }
}

class _ProfileCard extends StatelessWidget {
  const _ProfileCard({
    required this.entry,
    required this.state,
    required this.today,
    required this.onSecrets,
    required this.onEdit,
    required this.onDuplicate,
    required this.onShare,
    required this.onCopyForAi,
    required this.onCopyLog,
    required this.onDelete,
  });

  /// Puts the status and the log of this profile into the clipboard as text,
  /// for an AI that helps with finding the fault: with the status as the card
  /// calls it, and with or without the people.
  final void Function(String status, {required bool withPeople}) onCopyForAi;

  /// Puts the log of this card into the clipboard, the way it stands there.
  final VoidCallback onCopyLog;

  /// Puts the rooms of this profile into the clipboard as text, for someone who
  /// brings their own fish.
  final VoidCallback onShare;

  final ProfileEntry entry;
  final DeskState state;
  final String today;

  /// Opens the secrets. The hint about a missing key leads to where one stores
  /// it.
  final VoidCallback onSecrets;
  final VoidCallback onEdit;
  final VoidCallback onDuplicate;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final doc = entry.doc;
    final runningHere = state.running.contains(entry.name);
    final starting = state.starting(entry.name);
    // A fish that this window did not start, for example from a terminal. It
    // holds the lock of the bot: as long as it runs, this window cannot start
    // one of its own.
    final runningElsewhere = entry.running && !runningHere && !state.on;
    final running = runningHere || runningElsewhere;
    final log = state.logOf(entry.name);
    final runError = state.runErrorOf(entry.name);
    final provider = doc == null ? null : state.providerOf(doc.provider);
    final keys = state.keys;
    // If the key of the service is missing, the start would be sure to fail.
    // One should see that before pressing. As long as the check is still
    // running, it does not count as missing.
    final keyMissing =
        provider != null && keys != null && provider.needsKey && !keys.has(provider.id);

    final status = !entry.ok
        ? 'Invalid'
        : starting
        ? 'Starting'
        : (running ? 'Running' : 'Stopped');

    return Card(
      key: ValueKey('profile-${entry.name}'),
      margin: const EdgeInsets.only(bottom: 12),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Expanded(
                  child: Text(entry.name, style: theme.textTheme.titleLarge),
                ),
                _StatusLabel(
                  text: status,
                  kind: !entry.ok
                      ? _StatusKind.invalid
                      : (running ? _StatusKind.running : _StatusKind.stopped),
                ),
              ],
            ),
            const SizedBox(height: 8),
            if (doc == null) ...[
              _ErrorBox(
                text: entry.error ?? 'The program gave no reason.',
                mono: true,
              ),
              Text(entry.path, style: theme.textTheme.bodySmall),
            ] else ...[
              for (final room in doc.rooms) ...[
                Text(
                  // Who a table is built for, and which language is read there:
                  // the mother tongue of its owner, otherwise that of the seat.
                  room.seats.map(doc.tableText).join(' ⇄ '),
                  style: theme.textTheme.titleMedium,
                ),
                // Which doors the room runs over. On that depends whether the
                // conversation is encrypted on the way.
                _HintLine(
                  key: ValueKey('hint-door-${entry.name}-${doc.rooms.indexOf(room)}'),
                  text: connectionText(room),
                  hint: connectionHint,
                ),
              ],
              const SizedBox(height: 4),
              // Which service translates with which model. Since 20 November
              // 2026 that can be chosen per profile and therefore belongs on
              // the card.
              Text('${provider!.label} · ${doc.model}'),
              // Where the sentences go: to this computer, into one's own
              // network or to an outside service.
              if (entry.ai case final ai?)
                if (aiPlaceText(ai) case final where?)
                  _HintLine(
                    key: ValueKey('hint-ai-${entry.name}'),
                    text: where,
                    hint: aiPlaceHint,
                  ),
              const SizedBox(height: 4),
              // For whom this fish translates. Since 20 November 2026 a fish
              // writes only at the tables it serves: that of its host and those
              // of the invited. At the others it only reads along; one should
              // see that without opening the profile.
              Wrap(
                spacing: 24,
                runSpacing: 4,
                children: [
                  Text(servesText(doc)),
                  if (readOnlyText(doc) case final readOnly?) Text(readOnly),
                ],
              ),
              const SizedBox(height: 4),
              Text(
                'Channels ${[for (final room in doc.rooms) for (final seat in room.seats) seat.channel].join(', ')}',
                style: theme.textTheme.bodySmall,
              ),
              const SizedBox(height: 8),
              Wrap(
                spacing: 24,
                runSpacing: 4,
                children: [
                  Text(_people(doc.people.length)),
                  Text(
                    doc.aiNames.isEmpty
                        ? 'translator only'
                        : 'AI answers to ${doc.aiNames.join(', ')}',
                  ),
                  Text(_usage(entry.usage, today)),
                  // Nemesus on 20 November 2026: in the overview it could not
                  // be seen which language stays untranslated.
                  Text(_neutral(doc.rooms)),
                ],
              ),
            ],
            if (keyMissing)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Align(
                  alignment: Alignment.centerLeft,
                  child: TextButton.icon(
                    onPressed: onSecrets,
                    style: TextButton.styleFrom(
                      foregroundColor: theme.colorScheme.error,
                    ),
                    icon: const Icon(Icons.error_outline, size: 18),
                    label: Text('No key stored for ${provider.label}'),
                  ),
                ),
              ),
            if (runningElsewhere)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(
                  'Started outside this window. Stop it where it was started.',
                  style: theme.textTheme.bodySmall,
                ),
              ),
            if (runError != null)
              Padding(
                padding: const EdgeInsets.only(top: 12),
                child: _ErrorBox(text: runError),
              ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                // No start and no stop per profile: the fish has one switch for
                // all, at the top of the window. A profile that is saved while
                // the fish is on, it takes up anew.
                if (doc != null) ...[
                  OutlinedButton(onPressed: onEdit, child: const Text('Edit')),
                  OutlinedButton(
                    onPressed: onDuplicate,
                    child: const Text('Duplicate'),
                  ),
                  Tooltip(
                    message:
                        'Copies the rooms of this profile as text, for someone who brings '
                        'a fish of their own. They paste it into a new profile.',
                    child: OutlinedButton(
                      key: ValueKey('share-${entry.name}'),
                      onPressed: onShare,
                      child: const Text('Share rooms'),
                    ),
                  ),
                ],
                // Two buttons, so that the host chooses what they give an AI
                // (Nemesus on 23 November 2026). The first leaves out the
                // people; the second includes the whole profile. A profile that
                // the program refuses has only its reason and its log: there
                // the second does not exist.
                OutlinedButton(
                  key: ValueKey('copy-ai-${entry.name}'),
                  onPressed: () => onCopyForAi(status, withPeople: false),
                  child: const Text('Copy for an AI'),
                ),
                if (doc != null)
                  OutlinedButton(
                    key: ValueKey('copy-ai-people-${entry.name}'),
                    onPressed: () => onCopyForAi(status, withPeople: true),
                    child: const Text('Copy for an AI, with people'),
                  ),
                Tooltip(
                  // Taking the files away from a running fish would mean that
                  // it writes its state to a place that no longer exists.
                  message: state.on || running
                      ? 'Switch the fish off to delete a profile.'
                      : 'Move this profile to the trash folder',
                  child: OutlinedButton(
                    onPressed: state.on || running ? null : onDelete,
                    child: const Text('Delete'),
                  ),
                ),
              ],
            ),
            // Every card shows what concerns its profile, and what concerns the
            // whole fish, as long as its profile is running.
            if (runningHere || starting || log.isNotEmpty)
              _LogPanel(
                profile: entry.name,
                lines: log,
                path: state.logPathOf(entry.name),
                onCopy: onCopyLog,
              ),
          ],
        ),
      ),
    );
  }

  static String _people(int count) => switch (count) {
    0 => 'no people listed',
    1 => '1 person listed',
    _ => '$count people listed',
  };

  /// Which languages pass through untranslated, across all rooms of the
  /// profile.
  static String _neutral(List<Room> rooms) {
    final langs = <String>[];
    for (final room in rooms) {
      for (final lang in room.passThrough) {
        if (!langs.contains(lang)) langs.add(lang);
      }
    }
    return switch (langs.length) {
      0 => 'no neutral language',
      1 => '${langs.first} stays untranslated',
      _ => '${langs.join(', ')} stay untranslated',
    };
  }

  static String _usage(Usage? usage, String today) {
    // A saved usage from an earlier day does not count today.
    if (usage == null || usage.day != today || usage.translationTokens == 0) {
      return 'not used today';
    }
    return '${groupThousands(usage.translationTokens)} of '
        '${groupThousands(usage.allowedToday)} tokens today';
  }
}

/// A line of the card with an ⓘ at the end. What the line cannot say appears
/// only after a click on it, under the line, and disappears with the next.
///
/// Until 23 November 2026 the text opened as soon as the mouse was over the
/// line. Nemesus on that day (translated from German), while skimming the
/// cards: "I find that very disturbing."
class _HintLine extends StatefulWidget {
  const _HintLine({super.key, required this.text, required this.hint});

  final String text;
  final String hint;

  @override
  State<_HintLine> createState() => _HintLineState();
}

class _HintLineState extends State<_HintLine> {
  bool _open = false;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Flexible(child: Text(widget.text, style: theme.textTheme.bodySmall)),
            const SizedBox(width: 4),
            InkWell(
              borderRadius: BorderRadius.circular(12),
              onTap: () => setState(() => _open = !_open),
              child: Padding(
                padding: const EdgeInsets.all(2),
                child: Icon(
                  Icons.info_outline,
                  size: 16,
                  color: theme.colorScheme.onSurfaceVariant,
                  semanticLabel: 'What this line cannot say',
                ),
              ),
            ),
          ],
        ),
        if (_open)
          Padding(
            padding: const EdgeInsets.only(top: 2, bottom: 6),
            child: Text(
              widget.hint,
              style: theme.textTheme.bodySmall?.copyWith(fontStyle: FontStyle.italic),
            ),
          ),
      ],
    );
  }
}

enum _StatusKind { running, stopped, invalid }

class _StatusLabel extends StatelessWidget {
  const _StatusLabel({required this.text, required this.kind});

  final String text;
  final _StatusKind kind;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final (background, foreground) = switch (kind) {
      _StatusKind.running => (scheme.primaryContainer, scheme.onPrimaryContainer),
      _StatusKind.stopped => (scheme.surfaceContainerHighest, scheme.onSurfaceVariant),
      _StatusKind.invalid => (scheme.errorContainer, scheme.onErrorContainer),
    };
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
      decoration: BoxDecoration(
        color: background,
        borderRadius: BorderRadius.circular(16),
      ),
      child: Text(text, style: TextStyle(color: foreground)),
    );
  }
}

/// The one switch of the fish: on or off, for all profiles at once.
///
/// Decided by Nemesus on 21 November 2026. A bot has a single state in Discord
/// for all servers. With one switch per profile it looked green also where
/// nothing was being translated. With one switch for all, the green dot again
/// says what it shows.
class _FishSwitch extends StatelessWidget {
  const _FishSwitch({required this.state});

  final DeskState state;

  @override
  Widget build(BuildContext context) {
    final profiles = state.list?.profiles ?? const <ProfileEntry>[];
    final startable = profiles.where((entry) => entry.ok).length;
    // A fish that this window did not start, for example from a terminal. It
    // holds the lock of the bot.
    final elsewhere = !state.on && profiles.any((entry) => entry.running);

    if (state.on) {
      final serving = state.running.length;
      return Tooltip(
        message: 'Switches the fish off for all profiles. The bot goes offline.',
        child: FilledButton.tonalIcon(
          key: const ValueKey('fish-switch'),
          onPressed: state.switchOff,
          icon: const Icon(Icons.power_settings_new),
          label: Text('Switch off · $serving of ${profiles.length} running'),
        ),
      );
    }
    return Tooltip(
      message: elsewhere
          ? 'A fish started outside this window is running. Stop it there first.'
          : startable == 0
          ? 'There is no profile to start yet.'
          : 'Switches the fish on for all profiles.',
      child: FilledButton.icon(
        key: const ValueKey('fish-switch'),
        onPressed: elsewhere || startable == 0 ? null : state.switchOn,
        icon: const Icon(Icons.power_settings_new),
        label: const Text('Switch on'),
      ),
    );
  }
}

/// The last messages of the fish. It writes only IDs and reasons, never the
/// text of a message.
class _LogPanel extends StatelessWidget {
  const _LogPanel({
    required this.profile,
    required this.lines,
    required this.path,
    required this.onCopy,
  });

  /// The profile the log belongs to.
  final String profile;
  final List<String> lines;

  /// Puts the lines into the clipboard.
  final VoidCallback onCopy;

  /// The file that holds the same lines, if there is one.
  final String? path;

  @override
  Widget build(BuildContext context) {
    final count = lines.length;
    return ExpansionTile(
      tilePadding: EdgeInsets.zero,
      title: Text('Log ($count ${count == 1 ? 'line' : 'lines'})'),
      children: [
        Container(
          width: double.infinity,
          constraints: const BoxConstraints(maxHeight: 240),
          child: SingleChildScrollView(
            reverse: true,
            child: SelectionArea(
              child: Text(
                lines.join('\n'),
                style: const TextStyle(fontFamily: 'Consolas', fontSize: 13),
              ),
            ),
          ),
        ),
        Padding(
          padding: const EdgeInsets.only(top: 4, bottom: 8),
          child: Row(
            children: [
              // The lines, the way they stand there. Whoever wants to include
              // more takes the "Copy for an AI" buttons on the card.
              TextButton.icon(
                key: ValueKey('copy-log-$profile'),
                onPressed: lines.isEmpty ? null : onCopy,
                icon: const Icon(Icons.copy, size: 16),
                label: const Text('Copy log'),
              ),
              const SizedBox(width: 12),
              if (path != null)
                Expanded(
                  child: SelectableText(
                    'Also written to $path',
                    style: Theme.of(context).textTheme.bodySmall,
                  ),
                ),
            ],
          ),
        ),
      ],
    );
  }
}
