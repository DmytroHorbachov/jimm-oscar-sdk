<?php

declare(strict_types=1);

namespace Jimm\Oscar;

use Jimm\Oscar\Exception\ClosedException;
use Jimm\Oscar\Exception\InternalException;
use Jimm\Oscar\Exception\InvalidArgumentException;

/**
 * A signed-on ICQ account.
 *
 * ```php
 * $client = Client::connect('jimm.online', 5190, 100001, 'secret');
 * while (true) {
 *     foreach ($client->poll(1000) as $event) {
 *         if ($event['type'] === 'message') {
 *             $client->sendMessage($event['sender'], 'echo: ' . $event['text']);
 *         }
 *     }
 * }
 * ```
 *
 * The connection lives in a background thread of the native library, so it
 * keeps answering the server while PHP is busy. Events wait in a queue until
 * poll() picks them up. After a network failure the client reconnects by
 * itself and reports `disconnected` and `reconnecting` events.
 *
 * Every method throws an Exception\OscarException subclass on failure.
 * The event and data shapes are listed in docs/en/PHP.md.
 */
final class Client
{
    private bool $closed = false;

    private function __construct(
        private readonly int $handle,
        private readonly int $uin,
    ) {
    }

    /**
     * Signs on. Blocks until the contact list is loaded.
     *
     * @param array{
     *     tls?: bool,
     *     initial_status?: Status|string,
     *     client_name?: string,
     *     legacy_charset?: 'windows1251'|'latin1',
     *     auto_reconnect?: bool,
     *     request_timeout_ms?: int,
     *     fetch_offline_messages?: bool,
     *     allow_password_change_without_tls?: bool,
     *     client_profile?: string,
     *     capabilities?: list<string>,
     *     status_text?: string,
     *     x_status?: int,
     *     away_message?: string,
     *     x_status_title?: string,
     *     x_status_description?: string,
     *     roster_cache?: string,
     * } $options client_profile is a key from clientProfiles(), e.g.
     *     'qip_2005' (default: Jimm); capabilities are the application's own
     *     16-byte tags such as 'JimmVoiceCalls01', at most 16, announced so
     *     other clients know what this one understands (they see them in
     *     presence `capabilities` as hex); x_status is a mood id, 0 to 35;
     *     away_message is given to those who ask while away; x_status_title
     *     and x_status_description to clients that ask while a mood is set;
     *     roster_cache is what rosterCache() returned in an earlier run: if
     *     the contact list has not changed since, it is not downloaded again
     */
    public static function connect(
        string $host,
        int $port,
        int|string $uin,
        string $password,
        array $options = [],
    ): self {
        if (($options['initial_status'] ?? null) instanceof Status) {
            $options['initial_status'] = $options['initial_status']->value;
        }
        if (isset($options['roster_cache'])) {
            $options['roster_cache'] = base64_encode($options['roster_cache']);
        }
        if (isset($options['capabilities'])) {
            $options['capabilities'] = array_map(
                static function (string $tag): string {
                    if (strlen($tag) !== 16) {
                        throw new InvalidArgumentException('invalid_argument', 'a capability must be 16 bytes');
                    }
                    return bin2hex($tag);
                },
                array_values($options['capabilities']),
            );
        }
        $reply = Native::connect([
            'host' => $host,
            'port' => $port,
            'uin' => (int) $uin,
            'password' => $password,
        ] + $options);

        return new self($reply['handle'], $reply['uin']);
    }

    /**
     * Clients to present as.
     *
     * @return list<array{key: string, name: string}>
     */
    public static function clientProfiles(): array
    {
        return Native::call(0, 'client_profiles');
    }

    /**
     * Every mood, by id.
     *
     * @return list<array{id: int, label: string}>
     */
    public static function xStatuses(): array
    {
        return Native::call(0, 'x_statuses');
    }

    /** Signs off when the object goes away. */
    public function __destruct()
    {
        try {
            $this->close();
        } catch (\Throwable) {
            // Nothing useful to do while the object is being destroyed.
        }
    }

    /** Own UIN. */
    public function uin(): int
    {
        return $this->uin;
    }

    // ---- events ----------------------------------------------------------

    /**
     * Returns the events that arrived, waiting up to $timeoutMs for the first.
     *
     * An empty array means nothing happened. With $timeoutMs = 0 it never
     * waits. Each event is an array with a 'type' key, e.g.
     * ['type' => 'message', 'sender' => 100002, 'text' => 'Привет', ...].
     *
     * @return list<array<string, mixed>>
     * @throws ClosedException when the client stopped for good
     */
    public function poll(int $timeoutMs = 1000, int $maxEvents = 100): array
    {
        return Native::poll($this->handle, max(0, $timeoutMs), max(1, $maxEvents));
    }

    /**
     * Yields events forever, until the client is closed.
     *
     * ```php
     * foreach ($client->events() as $event) { ... }
     * ```
     *
     * @return \Generator<int, array<string, mixed>>
     */
    public function events(int $timeoutMs = 1000): \Generator
    {
        while (!$this->closed) {
            try {
                $batch = $this->poll($timeoutMs);
            } catch (ClosedException) {
                return;
            }
            // not `yield from`: it would repeat the keys 0..n of every batch,
            // and iterator_to_array() would then drop events
            foreach ($batch as $event) {
                yield $event;
            }
        }
    }

    /** Signs off. Safe to call more than once. */
    public function close(): void
    {
        if ($this->closed) {
            return;
        }
        $this->closed = true;
        Native::close($this->handle);
    }

    // ---- presence and messages ------------------------------------------

    public function setStatus(Status $status): void
    {
        $this->call('set_status', ['status' => $status->value]);
    }

    /** Sets the status text others see; '' clears it. At most 251 bytes of UTF-8. */
    public function setStatusText(string $text): void
    {
        $this->call('set_status_text', ['text' => $text]);
    }

    /** Sets the mood by id, 0 to 35; null clears it. */
    public function setXStatus(?int $id): void
    {
        $this->call('set_x_status', ['id' => $id]);
    }

    /**
     * Sets the text others get when they ask while the user is away, not
     * available, occupied or in do-not-disturb mode; '' clears it. At most
     * 1024 bytes of UTF-8.
     */
    public function setAwayMessage(string $text): void
    {
        $this->call('set_away_message', ['text' => $text]);
    }

    /**
     * Sets the x-status title (at most 128 bytes) and description (at most
     * 1024 bytes) given to clients that ask while an x-status is set.
     */
    public function setXStatusText(string $title, string $description): void
    {
        $this->call('set_x_status_text', ['title' => $title, 'description' => $description]);
    }

    /**
     * Asks for a contact's away message: from the server, then from the
     * contact's client. Null if there is none or no answer came.
     */
    public function fetchAwayMessage(int $uin): ?string
    {
        return $this->call('fetch_away_message', ['uin' => $uin]);
    }

    /**
     * Asks a contact's client for its x-status text.
     *
     * @return array{title: string, description: string}|null null if there
     *     is none or no answer came within a few seconds
     */
    public function fetchXStatusText(int $uin): ?array
    {
        return $this->call('fetch_x_status_text', ['uin' => $uin]);
    }

    /**
     * Bytes sent and received since connect, over every connection and
     * reconnect, TLS included. Storing and showing them is up to the app; for
     * one session, subtract the value read at sign-on.
     *
     * @return array{bytes_sent: int, bytes_received: int}
     */
    public function traffic(): array
    {
        return $this->call('traffic');
    }

    /** The contact list as bytes to keep for the next run; see the roster_cache option. */
    public function rosterCache(): string
    {
        return base64_decode($this->call('roster_cache'), true);
    }

    /** Reports idle time; 0 clears it. */
    public function setIdle(int $seconds): void
    {
        $this->call('set_idle', ['seconds' => $seconds]);
    }

    /**
     * Sends a text message: up to 8000 bytes as encoded on the wire.
     *
     * Returns the message's id: its OSCAR cookie as 16 hex digits. The
     * recipient sees it as the `id` of the `message` event, and
     * `message_acked` carries it too. Use it to tie your own data to the
     * message (read receipts, edits, deletes).
     */
    public function sendMessage(int $to, string $text): string
    {
        return $this->call('send_message', ['to' => $to, 'text' => $text]);
    }

    public function setTyping(int $to, TypingState $state): void
    {
        $this->call('set_typing', ['to' => $to, 'state' => $state->value]);
    }

    /**
     * Reports the presence of users who are not contacts, as
     * `presence_changed` events, until the connection ends: call it again
     * after a reconnect. The contact list does not change.
     *
     * @param list<int> $uins
     */
    public function watchPresence(array $uins): void
    {
        $this->call('watch_presence', ['uins' => array_values($uins)]);
    }

    // ---- contact list ----------------------------------------------------

    /**
     * The contact list with presence.
     *
     * @return array{groups: list<array>, contacts: list<array>, visible: list<int>,
     *     invisible: list<int>, ignored: list<int>, privacy_mode: string, own_avatar: ?array}
     */
    public function roster(): array
    {
        return $this->call('roster');
    }

    /**
     * Adds a contact. If the user requires authorization, a request with
     * $authMessage is sent and the contact waits for the answer.
     *
     * @return 'added'|'authorization_requested'
     */
    public function addContact(int $uin, int $groupId, ?string $alias = null, string $authMessage = ''): string
    {
        return $this->call('add_contact', [
            'uin' => $uin,
            'group_id' => $groupId,
            'alias' => $alias,
            'auth_message' => $authMessage,
        ]);
    }

    public function removeContact(int $uin): void
    {
        $this->call('remove_contact', ['uin' => $uin]);
    }

    /** Sets an alias; null clears it. */
    public function renameContact(int $uin, ?string $alias): void
    {
        $this->call('rename_contact', ['uin' => $uin, 'alias' => $alias]);
    }

    public function moveContact(int $uin, int $groupId): void
    {
        $this->call('move_contact', ['uin' => $uin, 'group_id' => $groupId]);
    }

    /** Creates a group and returns its id. */
    public function addGroup(string $name): int
    {
        return $this->call('add_group', ['name' => $name]);
    }

    public function renameGroup(int $id, string $name): void
    {
        $this->call('rename_group', ['id' => $id, 'name' => $name]);
    }

    /** Deletes a group. It must be empty. */
    public function removeGroup(int $id): void
    {
        $this->call('remove_group', ['id' => $id]);
    }

    // ---- authorization ---------------------------------------------------

    public function requestAuthorization(int $uin, string $message = ''): void
    {
        $this->call('request_authorization', ['uin' => $uin, 'message' => $message]);
    }

    /** Answers an `authorization_requested` event. */
    public function respondAuthorization(int $uin, bool $grant, string $message = ''): void
    {
        $this->call('respond_authorization', ['uin' => $uin, 'grant' => $grant, 'message' => $message]);
    }

    /** Lets $uin add this account without asking first. */
    public function preAuthorize(int $uin): void
    {
        $this->call('pre_authorize', ['uin' => $uin]);
    }

    /** Removes this account from $uin's contact list. */
    public function removeSelfFrom(int $uin): void
    {
        $this->call('remove_self_from', ['uin' => $uin]);
    }

    // ---- privacy ---------------------------------------------------------

    public function addToList(PrivacyList $list, int $uin): void
    {
        $this->call('add_to_list', ['list' => $list->value, 'uin' => $uin]);
    }

    public function removeFromList(PrivacyList $list, int $uin): void
    {
        $this->call('remove_from_list', ['list' => $list->value, 'uin' => $uin]);
    }

    public function setPrivacyMode(PrivacyMode $mode): void
    {
        $this->call('set_privacy_mode', ['mode' => $mode->value]);
    }

    /** Whether others must ask before adding this account. */
    public function setAuthRequired(bool $authRequired, bool $webAware = false): void
    {
        $this->call('set_auth_required', ['auth_required' => $authRequired, 'web_aware' => $webAware]);
    }

    // ---- directory and profile ------------------------------------------

    /** @return list<array> */
    public function searchByUin(int $uin): array
    {
        return $this->call('search_by_uin', ['uin' => $uin]);
    }

    /**
     * Finds users by e-mail. Only users who chose to publish their e-mail
     * are found.
     *
     * @return list<array>
     */
    public function searchByEmail(string $email): array
    {
        return $this->call('search_by_email', ['email' => $email]);
    }

    /**
     * Finds users by name. Empty strings are ignored; set at least one.
     *
     * @return list<array>
     */
    public function searchByName(string $firstName = '', string $lastName = '', string $nickname = ''): array
    {
        return $this->call('search_by_name', [
            'first_name' => $firstName,
            'last_name' => $lastName,
            'nickname' => $nickname,
        ]);
    }

    /**
     * Finds users matching every set criterion at once, as jimmapp searches.
     * Empty strings are left out; at least one criterion must be set, or
     * everyone (with no nickname: everyone). online_only keeps only users
     * online now and is not a criterion alone.
     *
     * @param array{
     *     uin?: int,
     *     nickname?: string,
     *     first_name?: string,
     *     last_name?: string,
     *     email?: string,
     *     city?: string,
     *     keyword?: string,
     *     online_only?: bool,
     *     everyone?: bool,
     * } $query
     * @return list<array<string, mixed>>
     */
    public function searchWhitePages(array $query): array
    {
        return $this->call('search_white_pages', $query);
    }

    /**
     * Every section of a user's profile.
     *
     * @return array{basic: array, more: array, work: array, notes: string}
     */
    public function profile(int $uin): array
    {
        return $this->call('profile', ['uin' => $uin]);
    }

    /**
     * Replaces the basic section of own profile. Missing fields become empty,
     * so pass the whole section: take it from profile() and change what you need.
     */
    public function updateBasicInfo(array $basic): void
    {
        $this->call('update_basic_info', $basic);
    }

    /** Replaces the personal section (age, gender, birthday, homepage). */
    public function updateMoreInfo(array $more): void
    {
        $this->call('update_more_info', $more);
    }

    /** Replaces the work section. */
    public function updateWorkInfo(array $work): void
    {
        $this->call('update_work_info', $work);
    }

    /** Sets "about me". */
    public function updateNotes(string $notes): void
    {
        $this->call('update_notes', ['notes' => $notes]);
    }

    /**
     * ICQ passwords are 6 to 8 ASCII characters. Needs TLS, or the
     * `allow_password_change_without_tls` option: the new password is sent
     * in clear text.
     */
    public function changePassword(string $newPassword): void
    {
        $this->call('change_password', ['password' => $newPassword]);
    }

    /**
     * Sends the application's own data to another client: a call signal, a
     * read receipt, anything the application defines. It goes in a channel 2
     * message under `$capability`, 16 bytes of the application's choosing
     * such as `'JimmVoiceCalls01'`, byte for byte as jimmapp sends it. The
     * recipient gets a `custom` event. The SDK gives the data no meaning and
     * does not split it: up to 8000 bytes.
     *
     * Returns the message id once the server accepted it. The server does not
     * store such messages: an offline recipient gives an exception.
     */
    public function sendCustom(int $to, string $capability, string $payload): string
    {
        if (strlen($capability) !== 16) {
            throw new InvalidArgumentException('invalid_argument', 'capability must be 16 bytes');
        }
        return $this->call('send_custom', [
            'to' => $to,
            'capability' => bin2hex($capability),
            'payload' => base64_encode($payload),
        ]);
    }

    /** Removes the avatar: contacts stop seeing it. */
    public function clearAvatar(): void
    {
        $this->call('clear_avatar');
    }

    /**
     * Uploads and sets the avatar: JPEG, GIF or PNG bytes, up to 64 KiB.
     *
     * @return array{kind: int, flags: int, hash: string}
     */
    public function setAvatar(string $image): array
    {
        return $this->call('set_avatar', ['image' => base64_encode($image)]);
    }

    /**
     * Downloads a contact's avatar; returns the image bytes.
     *
     * @param array{kind: int, flags: int, hash: string} $avatar from the contact's presence
     */
    public function fetchAvatar(int $uin, array $avatar): string
    {
        $image = base64_decode($this->call('fetch_avatar', ['uin' => $uin, 'avatar' => $avatar]), true);
        if ($image === false) {
            throw new InternalException('internal', 'native library returned an invalid image encoding');
        }

        return $image;
    }

    // ---- low level -------------------------------------------------------

    /**
     * Calls a native method by name. Use it for methods this class does not
     * wrap yet; see docs/en/PHP.md.
     */
    public function call(string $method, array $args = []): mixed
    {
        if ($this->closed) {
            throw new ClosedException('closed', 'client is closed');
        }

        return Native::call($this->handle, $method, $args);
    }
}
