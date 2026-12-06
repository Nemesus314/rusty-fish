// Editing a profile. The window only collects; whether the result is valid is
// decided by the program on saving. If it refuses, its reason stands word for
// word above the form, and nothing of what was typed is lost.

import 'package:material_ui/material_ui.dart';

import 'cli.dart';
import 'language_field.dart';
import 'model.dart';
import 'paste_rooms.dart';

class ProfileEditorPage extends StatefulWidget {
  const ProfileEditorPage({
    super.key,
    required this.cli,
    required this.initial,
    required this.isNew,
    required this.existingNames,
    this.providers = fallbackProviders,
    this.providersListed = false,
    this.languages = const [],
    this.scrollTo,
  });

  final FishCli cli;
  final ProfileDoc initial;

  /// The section at which the form should open: "rooms" or "people". If not
  /// given, at the very top.
  final String? scrollTo;

  /// The AI services the program names. The selection shows exactly these.
  final List<Provider> providers;

  /// Whether the list really comes from the program. An older program does not
  /// know the service being given with the question about the models.
  final bool providersListed;

  /// The languages the program suggests. Empty: free fields as before.
  final List<Language> languages;

  /// New or copy: the name can then still be chosen freely.
  final bool isNew;

  /// The names that already exist. A new profile must not replace one.
  final Set<String> existingNames;

  @override
  State<ProfileEditorPage> createState() => _ProfileEditorPageState();
}

/// The choice in the form. "Nothing given" needs a value of its own, because a
/// selection list with an empty value shows nothing.
enum _Form { none, female, male }

_Form _formOf(Gender? gender) => switch (gender) {
  Gender.female => _Form.female,
  Gender.male => _Form.male,
  null => _Form.none,
};

Gender? _genderOf(_Form form) => switch (form) {
  _Form.female => Gender.female,
  _Form.male => Gender.male,
  _Form.none => null,
};

class _SeatDraft {
  _SeatDraft(Seat seat)
    : door = seat.door,
      channel = TextEditingController(text: seat.channel),
      lang = TextEditingController(text: seat.lang),
      form = _formOf(seat.gender),
      owner = seat.owner ?? '';

  /// The door at which this table stands. Since 23 November 2026 every table
  /// chooses it for itself: a room can have tables at Discord and at Matrix.
  String door;
  final TextEditingController channel;
  final TextEditingController lang;
  _Form form;

  /// Who the table belongs to: the name of the person, otherwise their ID (see
  /// [_PersonDraft.ref]). Empty: nobody in particular.
  String owner;

  void dispose() {
    channel.dispose();
    lang.dispose();
  }
}

class _RoomDraft {
  _RoomDraft(Room room)
    : passThrough = TextEditingController(text: room.passThrough.join(', ')),
      contextLines = TextEditingController(text: '${room.contextLines}'),
      seats = [for (final seat in room.seats) _SeatDraft(seat)];

  final TextEditingController passThrough;
  final TextEditingController contextLines;
  final List<_SeatDraft> seats;

  void dispose() {
    passThrough.dispose();
    contextLines.dispose();
    for (final seat in seats) {
      seat.dispose();
    }
  }
}

class _PersonDraft {
  _PersonDraft(Person? person, this._doorsInUse)
    : name = TextEditingController(text: person?.name ?? ''),
      ids = {
        for (final door in knownDoors) door: TextEditingController(text: person?.idAt(door) ?? ''),
      },
      lang = TextEditingController(text: person?.lang ?? ''),
      neutral = TextEditingController(text: person?.neutral?.join(', ') ?? ''),
      // Until 20 November 2026 a new person began with the female form, because
      // a form was required. Since then it is optional.
      form = _formOf(person?.gender),
      formality = person?.formality ?? '',
      invited = person?.invited ?? false,
      _nothingNeutral = person?.neutral?.isEmpty ?? false {
    lastRef = ref;
  }

  /// The name the host gives this person.
  final TextEditingController name;

  /// The doors at which tables stand right now. The draft asks the form: with
  /// every table that changes its door, this can change.
  final List<String> Function() _doorsInUse;

  /// What tables point to this person with: with their name, otherwise with
  /// their ID at a door at which tables stand. That is also how the program
  /// writes it into the profile.
  String get ref {
    if (name.text.trim().isNotEmpty) {
      return name.text.trim();
    }
    for (final door in _doorsInUse()) {
      if (idAt(door).isNotEmpty) {
        return idAt(door);
      }
    }
    // An ID only at a door without a table: the person stays, and the program
    // says on saving what is missing.
    for (final door in knownDoors) {
      if (idAt(door).isNotEmpty) {
        return idAt(door);
      }
    }
    return '';
  }

  /// What the tables last pointed to. If [ref] changes because someone types
  /// the name, the tables of this person move along.
  String lastRef = '';

  /// The ID per door. Every door at which tables stand gets a field; the ID at
  /// another door is in no field but is kept: merely opening and saving must
  /// not lose any.
  final Map<String, TextEditingController> ids;

  /// The ID of this person at this door, as it stands right now.
  String idAt(String door) => ids[door]?.text.trim() ?? '';

  /// Does this value (a name or an ID) point to this person?
  bool answersTo(String what) =>
      what.isNotEmpty && (name.text.trim() == what || knownDoors.any((door) => idAt(door) == what));

  final TextEditingController lang;
  final TextEditingController neutral;
  _Form form;

  /// How this person is addressed: empty (unknown), familiar or respectful, in
  /// the words of the program.
  String formality;
  bool invited;

  /// The profile said explicitly: for this person nothing stays untranslated
  /// (an empty list). In the field that looks like "nothing given". So that
  /// merely opening and saving does not turn it into "as in the room", the
  /// draft remembers the difference.
  final bool _nothingNeutral;

  /// The neutral languages, as they go into the profile. An empty field means:
  /// what is in the room applies.
  List<String>? get neutralLangs {
    final langs = [
      for (final lang in neutral.text.split(','))
        if (lang.trim().isNotEmpty) lang.trim(),
    ];
    if (langs.isEmpty) {
      return _nothingNeutral ? const [] : null;
    }
    return langs;
  }

  void dispose() {
    name.dispose();
    for (final id in ids.values) {
      id.dispose();
    }
    lang.dispose();
    neutral.dispose();
  }
}

class _ProfileEditorPageState extends State<ProfileEditorPage> {
  late final TextEditingController _name;
  late final TextEditingController _model;
  late final TextEditingController _baseUrl;
  late final TextEditingController _host;
  late final TextEditingController _tokens;
  late final TextEditingController _questions;
  late final List<TextEditingController> _aiNames;
  late final List<_RoomDraft> _rooms;
  late final List<_PersonDraft> _people;

  String? _error;
  String? _modelsError;
  bool _saving = false;
  bool _loadingModels = false;

  /// The ID of the chosen AI service.
  late String _provider;

  /// The doors at which tables stand right now, Discord before Matrix. The
  /// fields follow from that: one ID field per door for the people, and the
  /// explanations name what is needed at these doors.
  ///
  /// Until 23 November 2026 a profile chose its door once, under General.
  /// Decided by Nemesus on that day: the door is chosen per table.
  List<String> _doorsInUse() {
    final used = {for (final seat in _rooms.expand((room) => room.seats)) seat.door};
    return [
      for (final door in knownDoors)
        if (used.contains(door)) door,
      // A door that this window does not know counts too.
      for (final door in used)
        if (!knownDoors.contains(door)) door,
    ];
  }

  /// The one door at which all tables stand, or `null` in a profile with tables
  /// at several.
  String? get _onlyDoor {
    final doors = _doorsInUse();
    return doors.length == 1 ? doors.single : null;
  }

  /// The service was changed, but the model still comes from the old one. Then
  /// there is a hint at the model field until something new is entered there.
  bool _modelFromOtherService = false;

  /// The choice in the form: the services of the program and, if the profile
  /// names one that the program does not list (any more), that one too.
  /// Otherwise a profile would be silently changed by merely opening and
  /// saving.
  late final List<Provider> _choices;

  Provider get _service => _choices.firstWhere((p) => p.id == _provider);

  @override
  void initState() {
    super.initState();
    final doc = widget.initial;
    _provider = doc.provider;
    _choices = [
      ...widget.providers,
      if (!widget.providers.any((p) => p.id == doc.provider))
        Provider(id: doc.provider, label: doc.provider, baseUrl: null, needsKey: true),
    ];
    _name = TextEditingController(text: doc.name);
    _model = TextEditingController(text: doc.model);
    _baseUrl = TextEditingController(text: doc.baseUrl ?? '');
    _host = TextEditingController(text: doc.host);
    _tokens = TextEditingController(text: '${doc.limits.translationTokensPerDay}');
    _questions = TextEditingController(text: '${doc.limits.questionsPerGuestPerDay}');
    _aiNames = [for (final name in doc.aiNames) TextEditingController(text: name)];
    _rooms = [for (final room in doc.rooms) _RoomDraft(room)];
    _people = [for (final person in doc.people) _watched(_PersonDraft(person, _doorsInUse))];
    _pointSeatsAtPeople();
    // The hint about the name appears already while typing.
    _name.addListener(_redraw);
    // The selection "Whose table" names the host with their ID, and the tick
    // "Invited" depends on who the host is. Tables that point to the host with
    // their ID move along when it changes.
    _lastHost = _hostId;
    _host.addListener(_followHost);
    final section = widget.scrollTo;
    if (section != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _show(section));
    }
    // Whoever touches the model after a change of service has seen the hint
    // about it. It then disappears.
    _model.addListener(_modelTouched);
  }

  void _modelTouched() {
    if (_modelFromOtherService && mounted) {
      setState(() => _modelFromOtherService = false);
    }
  }

  /// A profile can point to a person with the name or with the ID. In the form
  /// every table points to its owner uniformly with [_PersonDraft.ref], so that
  /// the selection finds them.
  void _pointSeatsAtPeople() {
    for (final seat in _rooms.expand((room) => room.seats)) {
      for (final person in _people) {
        if (person.answersTo(seat.owner)) {
          seat.owner = person.ref;
          break;
        }
      }
    }
  }

  /// Puts in rooms that someone has passed on, together with the people at
  /// their tables. What the form held in rooms and people until then is
  /// replaced: two fish in one room must enter the same room.
  ///
  /// Nobody is invited afterwards, and who the host is, the person pasting has
  /// said themselves in the dialog.
  Future<void> _pasteRooms() async {
    final pasted = await showDialog<PastedRooms>(
      context: context,
      builder: (_) => const PasteRoomsDialog(),
    );
    if (pasted == null || !mounted) {
      return;
    }
    setState(() {
      for (final room in _rooms) {
        room.dispose();
      }
      for (final person in _people) {
        person.dispose();
      }
      // The doors come with the rooms: every table brings its own.
      _rooms
        ..clear()
        ..addAll([for (final room in pasted.shared.rooms) _RoomDraft(room)]);
      _people
        ..clear()
        ..addAll([
          for (final person in pasted.shared.people) _watched(_PersonDraft(person, _doorsInUse)),
        ]);
      _pointSeatsAtPeople();
      final me = pasted.me;
      if (me != null) {
        // The pasted tables stand as the text names them: none moves along with
        // the host here.
        _lastHost = me;
        _host.text = me;
      }
    });
  }

  final _roomsKey = GlobalKey();
  final _peopleKey = GlobalKey();

  /// Scrolls the form to a section.
  void _show(String section) {
    final target = switch (section) {
      'rooms' => _roomsKey.currentContext,
      'people' => _peopleKey.currentContext,
      _ => null,
    };
    if (target != null) {
      Scrollable.ensureVisible(target);
    }
  }

  /// ID and mother tongue of a person are also in the selection "Whose table".
  /// If something changes there, the selection must show it.
  _PersonDraft _watched(_PersonDraft person) {
    void followed() => _followRef(person);
    person.name.addListener(followed);
    for (final id in person.ids.values) {
      id.addListener(followed);
    }
    person.lang.addListener(_redraw);
    return person;
  }

  /// The name or the ID of a person has changed. The tables that pointed to
  /// them keep pointing to them.
  void _followRef(_PersonDraft person) {
    final before = person.lastRef;
    final now = person.ref;
    // As long as a person has neither name nor ID for a moment, for example
    // because someone first empties the ID and then types the name, their
    // tables stay where they are and move along as soon as something is there
    // again. Measured by Nemesus on 21 November 2026: until then the table lost
    // its owner in this order.
    if (now.isNotEmpty && before != now) {
      // Only if no other person carries the same value: otherwise it could not
      // be said whose tables should move along.
      final shared = _people.any((other) => other != person && other.ref == before);
      if (before.isNotEmpty && !shared) {
        for (final seat in _rooms.expand((room) => room.seats)) {
          if (seat.owner == before) {
            seat.owner = now;
          }
        }
      }
      person.lastRef = now;
    }
    _redraw();
  }

  /// What last stood in the field as host; see [_followHost].
  String _lastHost = '';

  /// The entry for the host has changed. The tables that pointed to the host
  /// with the old ID keep pointing to them.
  ///
  /// Measured by Nemesus on 26 November 2026 in Linux Mint: in a profile he
  /// stood as host with a mistyped ID that lacked three characters, and both
  /// tables were set to "You (host)". He corrected the ID under "General" and
  /// saved. The tables kept pointing to the old one, so counted as those of a
  /// stranger, and the fish would have written at none of them any more;
  /// nothing pointed this out. In his words (translated): "Please fix."
  void _followHost() {
    final before = _lastHost;
    final now = _hostId;
    // As with the people: as long as the field is empty for a moment, the
    // tables stay where they are and move along as soon as something is there
    // again.
    if (now.isNotEmpty && before != now) {
      // Only tables that pointed to the host with the bare ID. If someone among
      // the people has this value, the tables belong to that person and stay
      // with them, even if they are no longer the host.
      final someone = _people.any((person) => person.ref == before);
      if (before.isNotEmpty && !someone) {
        for (final seat in _rooms.expand((room) => room.seats)) {
          if (seat.owner == before) {
            seat.owner = now;
          }
        }
      }
      _lastHost = now;
    }
    _redraw();
  }

  /// The host, as it stands in the field: their ID or their name.
  String get _hostId => _host.text.trim();

  /// Is this person the host?
  bool _isHost(_PersonDraft person) => person.answersTo(_hostId);

  /// The person a table points to, as they stand in the form right now.
  _PersonDraft? _personAt(String ref) {
    if (ref.isEmpty) {
      return null;
    }
    for (final person in _people) {
      if (person.ref == ref) {
        return person;
      }
    }
    return null;
  }

  /// The mother tongue of a person, as it stands in the form right now.
  String? _motherTongue(String ref) {
    final lang = _personAt(ref)?.lang.text.trim() ?? '';
    return lang.isEmpty ? null : lang;
  }

  /// Who is on offer as owner of a table: nobody, the host and the people from
  /// "People". If the table belongs to someone the form does not name (any
  /// more), they stay as an entry of their own. Otherwise a profile would be
  /// silently changed by merely opening and saving.
  List<DropdownMenuItem<String>> _owners(String current) {
    String withTongue(String label, String id) {
      final tongue = _motherTongue(id);
      return tongue == null ? label : '$label · $tongue';
    }

    final host = _hostId;
    // Every value once: a selection does not tolerate a value twice, not even
    // for the moment in which two people have the same name.
    final choices = <String, String>{};
    // The host first. If they are not among the people, a table points to them
    // with their ID, as before 21 November 2026.
    for (final person in _people.where(_isHost)) {
      if (person.ref.isNotEmpty) {
        choices.putIfAbsent(person.ref, () => 'You (host) · ${person.ref}');
      }
    }
    if (choices.isEmpty && host.isNotEmpty) {
      choices[host] = 'You (host) · $host';
    }
    for (final person in _people) {
      if (person.ref.isNotEmpty) {
        choices.putIfAbsent(person.ref, () => person.ref);
      }
    }
    return [
      const DropdownMenuItem(value: '', child: Text('nobody in particular')),
      for (final MapEntry(key: ref, value: label) in choices.entries)
        DropdownMenuItem(
          value: ref,
          child: Text(withTongue(label, ref), overflow: TextOverflow.ellipsis),
        ),
      if (current.isNotEmpty && !choices.containsKey(current))
        DropdownMenuItem(
          value: current,
          child: Text('$current (not listed under People)', overflow: TextOverflow.ellipsis),
        ),
    ];
  }

  /// A table changes its door. Its ID stays; it does not apply at the new door
  /// and has to be entered anew. For the people an ID field appears for every
  /// door at which tables now stand.
  void _chooseSeatDoor(_SeatDraft seat, String door) {
    if (door == seat.door) {
      return;
    }
    setState(() {
      seat.door = door;
      // Whoever is entered without a name is called after their ID at a door in
      // use. If that changes, their tables move along.
      for (final person in _people) {
        _followRef(person);
      }
    });
  }

  /// The door at which a new table begins: that of the table before it.
  String _doorForNewSeat(_RoomDraft? room) {
    if (room != null && room.seats.isNotEmpty) {
      return room.seats.last.door;
    }
    final seats = _rooms.expand((room) => room.seats);
    return seats.isEmpty ? discordDoor : seats.last.door;
  }

  void _chooseService(String id) {
    if (id == _provider) {
      return;
    }
    setState(() {
      _provider = id;
      // The model stays, so that nothing disappears silently. At the new
      // service, though, it is almost certainly called something else.
      _modelFromOtherService = _model.text.trim().isNotEmpty;
      _modelsError = null;
      // A different address belonged to the old service. If it stayed, the
      // profile would go to the address of the old service with the key of the
      // new one.
      _baseUrl.clear();
    });
  }

  void _redraw() {
    if (mounted) {
      setState(() {});
    }
  }

  @override
  void dispose() {
    _name.dispose();
    _model.dispose();
    _baseUrl.dispose();
    _host.dispose();
    _tokens.dispose();
    _questions.dispose();
    for (final name in _aiNames) {
      name.dispose();
    }
    for (final room in _rooms) {
      room.dispose();
    }
    for (final person in _people) {
      person.dispose();
    }
    super.dispose();
  }

  /// The hint about the name, as long as it can still be chosen freely.
  String? get _nameProblem {
    if (!widget.isNew) {
      return null;
    }
    final name = _name.text;
    if (name.isEmpty) {
      return null;
    }
    if (!profileNamePattern.hasMatch(name)) {
      return 'Only a-z, 0-9, - and _ are possible, up to 40 characters.';
    }
    if (widget.existingNames.contains(name)) {
      return 'A profile named $name already exists.';
    }
    return null;
  }

  int? _number(TextEditingController field, String label) {
    final value = int.tryParse(field.text.trim());
    if (value == null || value < 0) {
      setState(() => _error = '"$label" must be a whole number.');
    }
    return (value == null || value < 0) ? null : value;
  }

  /// Builds from the form the profile as it goes to the program.
  ProfileDoc? _collect() {
    final tokens = _number(_tokens, 'Translation tokens per day');
    if (tokens == null) {
      return null;
    }
    final questions = _number(_questions, 'Questions to the AI per guest per day');
    if (questions == null) {
      return null;
    }
    final rooms = <Room>[];
    for (final (index, room) in _rooms.indexed) {
      final context = _number(
        room.contextLines,
        'Earlier messages for context (room ${index + 1})',
      );
      if (context == null) {
        return null;
      }
      rooms.add(
        Room(
          passThrough: [
            for (final lang in room.passThrough.text.split(','))
              if (lang.trim().isNotEmpty) lang.trim(),
          ],
          contextLines: context,
          seats: [
            for (final seat in room.seats)
              Seat(
                door: seat.door,
                channel: seat.channel.text.trim(),
                lang: seat.lang.text.trim(),
                gender: _genderOf(seat.form),
                owner: seat.owner.isEmpty ? null : seat.owner,
              ),
          ],
        ),
      );
    }
    final baseUrl = _baseUrl.text.trim();
    return ProfileDoc(
      name: _name.text.trim(),
      provider: _provider,
      model: _model.text.trim(),
      baseUrl: baseUrl.isEmpty ? null : baseUrl,
      host: _host.text.trim(),
      // A line into which nothing was typed is not a value.
      aiNames: [
        for (final name in _aiNames)
          if (name.text.trim().isNotEmpty) name.text.trim(),
      ],
      limits: Limits(
        translationTokensPerDay: tokens,
        questionsPerGuestPerDay: questions,
      ),
      rooms: rooms,
      people: [
        // A line without a name and without an ID is about nobody.
        for (final person in _people)
          if (person.ref.isNotEmpty)
            Person(
              id: person.idAt(discordDoor),
              matrix: person.idAt(matrixDoor),
              name: person.name.text.trim().isEmpty ? null : person.name.text.trim(),
              gender: _genderOf(person.form),
              formality: person.formality.isEmpty ? null : person.formality,
              lang: person.lang.text.trim().isEmpty ? null : person.lang.text.trim(),
              neutral: person.neutralLangs,
              invited: person.invited,
            ),
      ],
    );
  }

  Future<void> _save() async {
    if (_saving) {
      return;
    }
    final problem = _nameProblem;
    if (problem != null) {
      setState(() => _error = problem);
      return;
    }
    final doc = _collect();
    if (doc == null) {
      return;
    }
    setState(() {
      _saving = true;
      _error = null;
    });
    try {
      await widget.cli.saveProfile(doc);
    } on CliException catch (e) {
      if (mounted) {
        setState(() {
          _saving = false;
          _error = e.message;
        });
      }
      return;
    }
    if (mounted) {
      Navigator.of(context).pop(true);
    }
  }

  Future<void> _loadModels() async {
    setState(() {
      _loadingModels = true;
      _modelsError = null;
    });
    final List<String> models;
    try {
      models = await widget.cli.models(
        // An older program does not know this parameter; there the window asks
        // the way it did before there was a selection.
        provider: widget.providersListed ? _provider : null,
        baseUrl: _baseUrl.text,
      );
    } on CliException catch (e) {
      if (mounted) {
        setState(() {
          _loadingModels = false;
          _modelsError = e.message;
        });
      }
      return;
    }
    if (!mounted) {
      return;
    }
    setState(() => _loadingModels = false);
    final picked = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('Models at ${_service.label} (${models.length})'),
        content: SizedBox(
          width: 420,
          height: 460,
          child: ListView(
            children: [
              for (final id in models)
                ListTile(
                  dense: true,
                  title: Text(id),
                  onTap: () => Navigator.of(context).pop(id),
                ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Cancel'),
          ),
        ],
      ),
    );
    if (picked != null && mounted) {
      setState(() => _model.text = picked);
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final error = _error;
    return Scaffold(
      appBar: AppBar(
        title: Text(widget.isNew ? 'New profile' : 'Edit ${widget.initial.name}'),
        actions: [
          TextButton(
            onPressed: _saving ? null : () => Navigator.of(context).pop(false),
            child: const Text('Cancel'),
          ),
          const SizedBox(width: 8),
          FilledButton(
            onPressed: _saving ? null : _save,
            child: const Text('Save'),
          ),
          const SizedBox(width: 16),
        ],
      ),
      body: SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(24, 8, 24, 32),
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 920),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (error != null)
                  Container(
                    key: const ValueKey('editor-error'),
                    width: double.infinity,
                    margin: const EdgeInsets.only(bottom: 16),
                    padding: const EdgeInsets.all(16),
                    decoration: BoxDecoration(
                      color: theme.colorScheme.errorContainer,
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: SelectionArea(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            'Not saved',
                            style: theme.textTheme.titleMedium?.copyWith(
                              color: theme.colorScheme.onErrorContainer,
                            ),
                          ),
                          const SizedBox(height: 4),
                          Text(
                            error,
                            style: TextStyle(
                              color: theme.colorScheme.onErrorContainer,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                _general(),
                _ai(),
                _limits(),
                _roomsSection(),
                _peopleSection(),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _general() {
    final modelsError = _modelsError;
    final service = _service;
    return _Section(
      title: 'General',
      children: [
        TextField(
          key: const ValueKey('field-name'),
          controller: _name,
          enabled: widget.isNew,
          decoration: InputDecoration(
            labelText: 'Name',
            helperText: widget.isNew
                ? 'Only a-z, 0-9, - and _. Up to 40 characters.'
                : 'The name of a saved profile is fixed. Duplicate it to get another name.',
            errorText: _nameProblem,
          ),
        ),
        const SizedBox(height: 16),
        // Nemesus on 20 November 2026 (translated from German): "The option to
        // switch AIs in the profile should stay, though." Until then there was
        // only an address field here ("Service address (optional)"), into which
        // one had to type the address of another service oneself.
        DropdownButtonFormField<String>(
          key: const ValueKey('field-provider'),
          initialValue: _provider,
          isExpanded: true,
          decoration: InputDecoration(
            labelText: 'AI service',
            helperText: service.needsKey
                ? 'Who translates. Its key is kept under Secrets.'
                : 'Who translates. A key is optional for this one.',
          ),
          items: [
            for (final provider in _choices)
              DropdownMenuItem(value: provider.id, child: Text(provider.label)),
          ],
          onChanged: (id) {
            if (id != null) {
              _chooseService(id);
            }
          },
        ),
        const SizedBox(height: 16),
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(
              child: TextField(
                key: const ValueKey('field-model'),
                controller: _model,
                decoration: InputDecoration(
                  labelText: 'Model',
                  helperText: _modelFromOtherService
                      ? 'Model names differ between services. Check that this one exists at ${service.label}.'
                      : 'The AI model that translates.',
                  helperMaxLines: 2,
                  errorText: modelsError,
                  errorMaxLines: 4,
                ),
              ),
            ),
            const SizedBox(width: 12),
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: OutlinedButton(
                onPressed: _loadingModels ? null : _loadModels,
                child: const Text('Load models'),
              ),
            ),
          ],
        ),
        const SizedBox(height: 16),
        if (service.needsAddress)
          // Without a usual address the person must say where their model can
          // be reached. Whether they have done so, the program checks.
          TextField(
            key: const ValueKey('field-base-url'),
            controller: _baseUrl,
            decoration: const InputDecoration(
              labelText: 'Address of your model',
              hintText: 'http://localhost:11434/v1',
              helperText:
                  'Needed. For example http://localhost:11434/v1. '
                  'The service must speak the OpenAI chat format.',
              helperMaxLines: 2,
            ),
          )
        else
          // The program knows the usual address. Another one is needed only by
          // whoever reaches the service by a detour; therefore collapsed.
          Theme(
            data: Theme.of(context).copyWith(dividerColor: Colors.transparent),
            child: ExpansionTile(
              // A state of its own per service: after a change the field is
              // closed again, because the address of the old service is gone.
              key: ValueKey('address-$_provider'),
              tilePadding: EdgeInsets.zero,
              childrenPadding: const EdgeInsets.only(bottom: 8),
              initiallyExpanded: _baseUrl.text.trim().isNotEmpty,
              title: const Text('Different address (optional)'),
              children: [
                TextField(
                  key: const ValueKey('field-base-url'),
                  controller: _baseUrl,
                  decoration: InputDecoration(
                    labelText: 'Address',
                    helperText: service.baseUrl == null
                        ? 'Leave empty for the usual address of ${service.label}.'
                        : 'Leave empty for the usual address of ${service.label}: ${service.baseUrl}',
                    helperMaxLines: 2,
                  ),
                ),
              ],
            ),
          ),
        const SizedBox(height: 16),
        TextField(
          key: const ValueKey('field-host'),
          controller: _host,
          decoration: InputDecoration(
            // If all tables stand at one door, the field is named after it, as
            // before. In a profile with tables at both, the ID at one is
            // enough.
            labelText: switch (_onlyDoor) {
              final door? => 'Your ${doorLabel(door)} user ID',
              null => 'Your user ID',
            },
            helperText: switch (_onlyDoor) {
              matrixDoor =>
                'Looks like @name:server. Your Matrix app shows it in your own profile.',
              null =>
                'Your Discord user ID (digits) or your Matrix user ID (@name:server). '
                    'One of the two is enough; the other can stand under People.',
              _ =>
                'In Discord: right-click your own name, then Copy User ID. '
                    'Needs Developer Mode (Settings, Advanced).',
            },
            helperMaxLines: 2,
          ),
        ),
      ],
    );
  }

  Widget _ai() {
    return _Section(
      title: 'AI',
      children: [
        Text(
          // Measured by Nemesus on 22 November 2026: a fish without a call name
          // stayed silent however it was addressed, and nothing said why.
          _aiNames.isEmpty
              ? 'No call name: the AI only translates and answers nobody. '
                    'Add a name if you want to talk to it.'
              : 'You and the people you invited talk to the AI by starting a message '
                    'with one of these names. Someone who brought a fish of their own '
                    'talks to their own AI; give two fish in one room different names.',
        ),
        const SizedBox(height: 8),
        for (final (index, name) in _aiNames.indexed)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Row(
              children: [
                Expanded(
                  child: TextField(
                    key: ValueKey('ai-name-$index'),
                    controller: name,
                    decoration: InputDecoration(
                      labelText: index == 0
                          ? 'Name the AI appears under'
                          : 'Also answers to',
                    ),
                  ),
                ),
                IconButton(
                  tooltip: 'Remove this name',
                  onPressed: () => setState(() => _aiNames.removeAt(index).dispose()),
                  icon: const Icon(Icons.close),
                ),
              ],
            ),
          ),
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: () => setState(() => _aiNames.add(TextEditingController())),
            icon: const Icon(Icons.add),
            label: const Text('Add name'),
          ),
        ),
      ],
    );
  }

  Widget _limits() {
    return _Section(
      title: 'Limits',
      children: [
        const Text('Everything runs on your AI key, so these are yours to set.'),
        const SizedBox(height: 8),
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(
              child: TextField(
                key: const ValueKey('field-tokens'),
                controller: _tokens,
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(
                  labelText: 'Translation tokens per day',
                  helperText: 'For everyone together. When used up, messages still arrive, untranslated.',
                  helperMaxLines: 2,
                ),
              ),
            ),
            const SizedBox(width: 16),
            Expanded(
              child: TextField(
                key: const ValueKey('field-questions'),
                controller: _questions,
                keyboardType: TextInputType.number,
                decoration: const InputDecoration(
                  labelText: 'Questions to the AI per guest per day',
                  helperText: 'You as the host have no limit.',
                ),
              ),
            ),
          ],
        ),
      ],
    );
  }

  Widget _roomsSection() {
    return _Section(
      key: _roomsKey,
      title: 'Rooms',
      children: [
        // Until 20 November 2026: "Every seat is a channel with a language."
        // Since a seat can be the table of a person, the word is given too.
        Text(switch (_onlyDoor) {
          matrixDoor =>
            'A room is one conversation. Every seat is a table: a Matrix room in one language. '
                'What is written at one table appears at all others in their language.',
          null =>
            'A room is one conversation. Every seat is a table: a Discord channel or a Matrix '
                'room in one language. What is written at one table appears at all others in '
                'their language, whichever door they stand at.',
          _ =>
            'A room is one conversation. Every seat is a table: a channel in one language. '
                'What is written at one table appears at all others in their language.',
        }),
        const SizedBox(height: 4),
        Text(
          'Door: where the table stands, a channel on Discord or a room on Matrix. '
          'The tables of one room may stand at different doors.',
          style: Theme.of(context).textTheme.bodySmall,
        ),
        const SizedBox(height: 4),
        if (_doorsInUse().contains(discordDoor))
          Text(
            'Channel ID: in Discord, right-click the channel, then Copy Channel ID. '
            'Language as a word, for example German.',
            style: Theme.of(context).textTheme.bodySmall,
          ),
        if (_doorsInUse().contains(matrixDoor))
          Text(
            'Room ID: the internal ID of the Matrix room, which starts with ! (in Element: '
            'room settings, Advanced). Invite the account of the fish into each room. '
            'Language as a word, for example German.',
            style: Theme.of(context).textTheme.bodySmall,
          ),
        const SizedBox(height: 4),
        Text(
          'Whose table: the person who reads there. Their mother tongue then decides the '
          'language. Your fish reads at every table, but writes only at yours and at '
          'those of people you invited.',
          style: Theme.of(context).textTheme.bodySmall,
        ),
        // Whoever comes into someone else's room with their own fish must enter
        // the same room. Typing it off means: one transposed digit, and nothing
        // fits, without anything saying so. Therefore paste.
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            key: const ValueKey('paste-rooms'),
            onPressed: _pasteRooms,
            icon: const Icon(Icons.content_paste, size: 18),
            label: const Text('Paste rooms someone shared with you'),
          ),
        ),
        const SizedBox(height: 4),
        for (final (r, room) in _rooms.indexed) _room(r, room),
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: () => setState(
              () => _rooms.add(
                _RoomDraft(
                  Room(
                    // As with the new profile: English is pre-filled.
                    passThrough: const ['English'],
                    contextLines: 10,
                    seats: [
                      Seat(door: _doorForNewSeat(null), channel: '', lang: ''),
                      Seat(door: _doorForNewSeat(null), channel: '', lang: ''),
                    ],
                  ),
                ),
              ),
            ),
            icon: const Icon(Icons.add),
            label: const Text('Add room'),
          ),
        ),
      ],
    );
  }

  Widget _room(int r, _RoomDraft room) {
    final theme = Theme.of(context);
    return Container(
      margin: const EdgeInsets.only(bottom: 12),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        border: Border.all(color: theme.colorScheme.outlineVariant),
        borderRadius: BorderRadius.circular(8),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                child: Text('Room ${r + 1}', style: theme.textTheme.titleSmall),
              ),
              // A profile without a room would have nothing to do.
              if (_rooms.length > 1)
                TextButton(
                  onPressed: () => setState(() => _rooms.removeAt(r).dispose()),
                  child: const Text('Remove room'),
                ),
            ],
          ),
          const SizedBox(height: 8),
          for (final (s, seat) in room.seats.indexed) _seat(r, room, s, seat),
          Align(
            alignment: Alignment.centerLeft,
            child: TextButton.icon(
              onPressed: () => setState(
                () => room.seats.add(
                  _SeatDraft(Seat(door: _doorForNewSeat(room), channel: '', lang: '')),
                ),
              ),
              icon: const Icon(Icons.add),
              label: const Text('Add seat'),
            ),
          ),
          const SizedBox(height: 8),
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                flex: 3,
                child: LanguageField(
                  key: ObjectKey(room.passThrough),
                  fieldKey: ValueKey('room-$r-pass'),
                  controller: room.passThrough,
                  languages: widget.languages,
                  many: true,
                  decoration: const InputDecoration(
                    // Until 20 November 2026 the field was called "Languages
                    // that stay untranslated". Nemesus looked for the
                    // "Neutral-Sprache" and did not find it.
                    labelText: 'Neutral language (stays untranslated)',
                    helperText:
                        'For example English: a fallback everyone reads. Separate several with commas.',
                  ),
                ),
              ),
              const SizedBox(width: 16),
              Expanded(
                flex: 2,
                child: TextField(
                  key: ValueKey('room-$r-context'),
                  controller: room.contextLines,
                  keyboardType: TextInputType.number,
                  decoration: const InputDecoration(
                    labelText: 'Earlier messages for context',
                    helperText: 'Each one costs with every translation.',
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }

  /// The selection of the grammatical form, in the same shape as the fields
  /// next to it, so that a row of fields and selections stands on one line.
  Widget _formChoice({
    required Key key,
    required _Form value,
    required String tooltip,
    required ValueChanged<_Form> onChanged,
  }) {
    return SizedBox(
      width: 150,
      child: Tooltip(
        message: tooltip,
        child: InputDecorator(
          decoration: const InputDecoration(labelText: 'Form'),
          child: DropdownButtonHideUnderline(
            child: DropdownButton<_Form>(
              key: key,
              value: value,
              isDense: true,
              isExpanded: true,
              onChanged: (form) => onChanged(form ?? _Form.none),
              items: const [
                DropdownMenuItem(value: _Form.none, child: Text('no form given')),
                DropdownMenuItem(value: _Form.female, child: Text('female')),
                DropdownMenuItem(value: _Form.male, child: Text('male')),
              ],
            ),
          ),
        ),
      ),
    );
  }

  /// A seat: channel, language, whose table it is, and the form.
  Widget _seat(int r, _RoomDraft room, int s, _SeatDraft seat) {
    final tongue = _motherTongue(seat.owner);
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: Row(
        // Aligned at the top: a hint can stand under the language field, and
        // the fields next to it should not slide down then.
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 120,
            child: InputDecorator(
              decoration: const InputDecoration(labelText: 'Door'),
              child: DropdownButtonHideUnderline(
                child: DropdownButton<String>(
                  key: ValueKey('seat-$r-$s-door'),
                  value: seat.door,
                  isDense: true,
                  isExpanded: true,
                  onChanged: (door) => _chooseSeatDoor(seat, door ?? seat.door),
                  items: [
                    const DropdownMenuItem(value: discordDoor, child: Text('Discord')),
                    const DropdownMenuItem(value: matrixDoor, child: Text('Matrix')),
                    // A door that this window does not know stays: otherwise a
                    // profile would be changed by merely opening and saving.
                    if (!knownDoors.contains(seat.door))
                      DropdownMenuItem(value: seat.door, child: Text(doorLabel(seat.door))),
                  ],
                ),
              ),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            flex: 3,
            child: TextField(
              key: ValueKey('seat-$r-$s-channel'),
              controller: seat.channel,
              decoration: InputDecoration(
                labelText: seat.door == matrixDoor ? 'Matrix room ID' : 'Discord channel ID',
              ),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            flex: 2,
            child: LanguageField(
              key: ObjectKey(seat.lang),
              fieldKey: ValueKey('seat-$r-$s-lang'),
              controller: seat.lang,
              languages: widget.languages,
              decoration: InputDecoration(
                labelText: 'Language',
                // Which language applies is decided by the program: the mother
                // tongue of the owner, otherwise that of the seat. The window
                // only says so, so that nobody fiddles with the wrong field.
                helperText: tongue == null
                    ? null
                    : 'The mother tongue of the owner applies: $tongue',
                helperMaxLines: 2,
              ),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            flex: 3,
            child: InputDecorator(
              decoration: const InputDecoration(labelText: 'Whose table'),
              child: DropdownButtonHideUnderline(
                child: DropdownButton<String>(
                  key: ValueKey('seat-$r-$s-owner'),
                  value: seat.owner,
                  isDense: true,
                  isExpanded: true,
                  onChanged: (id) => setState(() => seat.owner = id ?? ''),
                  items: _owners(seat.owner),
                ),
              ),
            ),
          ),
          const SizedBox(width: 12),
          _formChoice(
            key: ValueKey('seat-$r-$s-form'),
            value: seat.form,
            tooltip: 'Grammatical form of whoever usually sits here. Used only for grammar.',
            onChanged: (form) => setState(() => seat.form = form),
          ),
          // Fewer than two seats make no conversation.
          if (room.seats.length > 2)
            IconButton(
              tooltip: 'Remove this seat',
              onPressed: () => setState(() => room.seats.removeAt(s).dispose()),
              icon: const Icon(Icons.close),
            ),
        ],
      ),
    );
  }

  Widget _peopleSection() {
    return _Section(
      key: _peopleKey,
      title: 'People',
      children: [
        // Until 20 November 2026 only the grammatical form stood here. Nemesus
        // on the same day (translated from German): "whether it would not make
        // more sense to set the mother tongue and the neutral language per
        // Discord number."
        const Text(
          'Everyone listed here keeps their own language and grammatical form at every table. '
          'Everyone else gets what the seat says where they write.',
        ),
        const SizedBox(height: 4),
        Text(switch (_onlyDoor) {
          final door? =>
            'Name: your own label for this person, so you can see whose table is whose. '
                'It stays in this profile; neither ${doorLabel(door)} nor the AI gets it. '
                'The ${doorLabel(door)} user ID can follow later.',
          null =>
            'Name: your own label for this person, so you can see whose table is whose. '
                'It stays in this profile; neither Discord nor Matrix nor the AI gets it. '
                'The user IDs can follow later; a person needs one only where they write.',
        }, style: Theme.of(context).textTheme.bodySmall),
        const SizedBox(height: 4),
        Text(
          'Formality: how this person is addressed in what they read at their table, for '
          'languages that tell friends from elders. "unknown" follows what the writer wrote; '
          'into a language that makes every sentence choose a level, such as Korean, Japanese '
          'or Hindi, the fish then uses the polite everyday forms, not the intimate ones.',
          style: Theme.of(context).textTheme.bodySmall,
        ),
        const SizedBox(height: 4),
        Text(
          'Invited: your fish translates for this person, on your key. '
          'You as the host need no tick.',
          style: Theme.of(context).textTheme.bodySmall,
        ),
        const SizedBox(height: 12),
        for (final (index, person) in _people.indexed)
          _person(index, person, isHost: _isHost(person)),
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: () => setState(() => _people.add(_watched(_PersonDraft(null, _doorsInUse)))),
            icon: const Icon(Icons.add),
            label: const Text('Add person'),
          ),
        ),
      ],
    );
  }

  /// A person: ID, mother tongue, neutral languages, form, invitation.
  Widget _person(int index, _PersonDraft person, {required bool isHost}) {
    // One ID field per door at which tables stand. The field is named after its
    // door.
    final ids = [
      for (final door in _doorsInUse())
        if (person.ids[door] case final id?)
          Expanded(
            flex: 3,
            child: TextField(
              key: ValueKey('person-$index-$door'),
              controller: id,
              decoration: InputDecoration(labelText: '${doorLabel(door)} user ID'),
            ),
          ),
    ];
    // Two rows per person. At the top, who they are: name, mother tongue,
    // neutral languages, form, invitation. Below, how one reaches and addresses
    // them: their IDs and the formality.
    //
    // Until 23 November 2026 the ID was in the upper row. With two IDs (mixed
    // room) the labels there were cut off at a window width of 1280 points, and
    // with the formality a single field would stand alone in the second row
    // when there is one ID.
    final row = Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Expanded(
          flex: 2,
          child: TextField(
            key: ValueKey('person-$index-name'),
            controller: person.name,
            decoration: InputDecoration(
              labelText: 'Name',
              hintText: 'Robin',
              helperText: isHost ? 'This is you, the host.' : null,
              helperMaxLines: 2,
            ),
          ),
        ),
        const SizedBox(width: 12),
        Expanded(
          flex: 2,
          child: LanguageField(
            key: ObjectKey(person.lang),
            fieldKey: ValueKey('person-$index-lang'),
            controller: person.lang,
            languages: widget.languages,
            decoration: const InputDecoration(labelText: 'Mother tongue', hintText: 'Russian'),
          ),
        ),
        const SizedBox(width: 12),
        Expanded(
          flex: 3,
          child: LanguageField(
            key: ObjectKey(person.neutral),
            fieldKey: ValueKey('person-$index-neutral'),
            controller: person.neutral,
            languages: widget.languages,
            many: true,
            decoration: const InputDecoration(
              labelText: 'Neutral languages',
              helperText: 'Stay untranslated for this person. Empty: as in the room.',
              helperMaxLines: 3,
            ),
          ),
        ),
        const SizedBox(width: 12),
        _formChoice(
          key: ValueKey('person-$index-form'),
          value: person.form,
          tooltip: 'Grammatical form of this person. Used only for grammar.',
          onChanged: (form) => setState(() => person.form = form),
        ),
        const SizedBox(width: 4),
        Tooltip(
          message: isHost
              ? 'Your fish always translates for you.'
              : 'Your fish translates for whoever you invite, on your key.',
          child: Padding(
            // Set to the height of the field row, not to that of the label.
            padding: const EdgeInsets.only(top: 8),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Checkbox(
                  key: ValueKey('person-$index-invited'),
                  // The host needs no tick: their fish translates for them
                  // anyway. It is shown ticked and fixed; in the profile that
                  // changes nothing.
                  value: isHost || person.invited,
                  onChanged: isHost
                      ? null
                      : (ticked) => setState(() => person.invited = ticked ?? false),
                ),
                const Text('Invited'),
              ],
            ),
          ),
        ),
        IconButton(
          tooltip: 'Remove this person',
          onPressed: () => setState(() => _people.removeAt(index).dispose()),
          icon: const Icon(Icons.close),
        ),
      ],
    );
    // How this person is addressed.
    final formality = SizedBox(
      width: 190,
      child: InputDecorator(
        decoration: const InputDecoration(labelText: 'Formality'),
        child: DropdownButtonHideUnderline(
          child: DropdownButton<String>(
            key: ValueKey('person-$index-formality'),
            value: person.formality,
            isDense: true,
            isExpanded: true,
            onChanged: (how) => setState(() => person.formality = how ?? ''),
            items: [
              // The default says what the host knows: nothing. Nemesus on 23
              // November 2026: such a field needs "unknown", and that is often
              // the default.
              const DropdownMenuItem(value: '', child: Text('unknown')),
              const DropdownMenuItem(value: familiarFormality, child: Text('familiar')),
              const DropdownMenuItem(value: respectfulFormality, child: Text('respectful')),
              // A value that this window does not know stays: otherwise a
              // profile would be changed by merely opening and saving.
              if (!const ['', familiarFormality, respectfulFormality].contains(person.formality))
                DropdownMenuItem(value: person.formality, child: Text(person.formality)),
            ],
          ),
        ),
      ),
    );
    return Padding(
      // With two rows per person more distance to the next one is needed.
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(
        children: [
          row,
          const SizedBox(height: 8),
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final id in ids) ...[id, const SizedBox(width: 12)],
              formality,
            ],
          ),
        ],
      ),
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({super.key, required this.title, required this.children});

  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    return Card(
      margin: const EdgeInsets.only(bottom: 16),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: Theme.of(context).textTheme.titleMedium),
            const SizedBox(height: 12),
            ...children,
          ],
        ),
      ),
    );
  }
}
