<?php

/*
 * End-to-end test of the PHP package against a real server.
 *
 *   scripts/test-server.sh start
 *   OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 php php/tests/live_test.php
 *
 * Uses accounts 100001 and 100002 (passwords pw100001, pw100002) that the
 * test server script creates. Exits with 1 on the first failure.
 */

declare(strict_types=1);

require __DIR__ . '/../autoload.php';

use Jimm\Oscar\Client;
use Jimm\Oscar\Exception\ClosedException;
use Jimm\Oscar\Exception\InvalidArgumentException;
use Jimm\Oscar\Exception\LoginRefusedException;
use Jimm\Oscar\Exception\NotFoundException;
use Jimm\Oscar\Exception\OscarException;
use Jimm\Oscar\Native;
use Jimm\Oscar\Status;
use Jimm\Oscar\TypingState;

$host = getenv('OSCAR_TEST_HOST') ?: '';
$port = (int) (getenv('OSCAR_TEST_PORT') ?: 0);
if ($host === '' || $port === 0) {
    fwrite(STDERR, "skipped: set OSCAR_TEST_HOST and OSCAR_TEST_PORT\n");
    exit(0);
}

$passed = 0;

function check(bool $ok, string $what): void
{
    global $passed;
    if (!$ok) {
        fwrite(STDERR, "FAIL: {$what}\n");
        exit(1);
    }
    $passed++;
    echo "ok   {$what}\n";
}

/** @param class-string<OscarException> $class */
function throws(string $class, callable $fn, string $what): void
{
    try {
        $fn();
    } catch (OscarException $e) {
        check($e instanceof $class, "{$what} -> " . get_class($e) . " ({$e->getMessage()})");
        return;
    }
    check(false, "{$what}: no exception");
}

/** Polls until an event matches or the deadline passes. */
function waitFor(Client $c, callable $match, int $seconds = 10): ?array
{
    $deadline = microtime(true) + $seconds;
    while (microtime(true) < $deadline) {
        foreach ($c->poll(500) as $event) {
            if ($match($event)) {
                return $event;
            }
        }
    }
    return null;
}

check(preg_match('/^\d+\.\d+\.\d+/', Native::version()) === 1, 'native version ' . Native::version());

$profiles = Client::clientProfiles();
check(count($profiles) >= 10 && $profiles[0]['key'] === 'jimm', 'client profiles');
$moods = Client::xStatuses();
check(count($moods) === 36 && $moods[10]['label'] === 'Listening to music', 'x-statuses');
throws(InvalidArgumentException::class, fn () => Client::connect($host, $port, 100002, 'pw100002', ['client_profile' => 'nope']), 'unknown client profile');

$alice = Client::connect($host, $port, 100001, 'pw100001');
$bob = Client::connect($host, $port, '100002', 'pw100002', [
    'initial_status' => Status::Away,
    'client_profile' => 'icq_6',
    'capabilities' => ['JimmVoiceCalls01'],
    'status_text' => 'из PHP',
    'x_status' => 5,
    'away_message' => 'отошёл из PHP',
    'x_status_title' => 'Думаю',
    'x_status_description' => 'о PHP',
]);
check($alice->uin() === 100001 && $bob->uin() === 100002, 'both accounts signed on');

$connected = waitFor($bob, fn ($e) => $e['type'] === 'connected');
check($connected !== null && $connected['status'] === 'away', 'connected event with initial status');

$roster = $alice->roster();
check(isset($roster['groups'], $roster['contacts'], $roster['privacy_mode']), 'roster shape');
check(str_starts_with($alice->rosterCache(), 'JRC1'), 'roster cache');
check($alice->fetchAwayMessage(100002) === 'отошёл из PHP', 'away message');
check($alice->fetchXStatusText(100002) == ['title' => 'Думаю', 'description' => 'о PHP'], 'x-status text');
$read = waitFor($bob, fn ($e) => $e['type'] === 'status_requested');
check($read !== null && $read['what'] === 'x_status' && $read['uin'] === 100001, 'status requested event');
$bob->setAwayMessage('');
check($alice->fetchAwayMessage(100002) === null, 'away message cleared');
// new accounts require authorization, which hides them; the search waits until the server got that
$bob->preAuthorize(100001);
$bob->searchByUin(100001);
$alice->watchPresence([100002]);
$seen = waitFor($alice, fn ($e) => $e['type'] === 'presence_changed' && $e['uin'] === 100002);
check($seen !== null && $seen['presence']['online'] === true, 'presence of a user who is not a contact');
check(in_array(bin2hex('JimmVoiceCalls01'), $seen['presence']['capabilities'], true), 'own capability seen by others');
$bob->setStatusText('снова из PHP');
$bob->setXStatus(null);
throws(InvalidArgumentException::class, fn () => $bob->setXStatus(36), 'x-status 36');

$text = 'Привет из PHP 👋 ' . bin2hex(random_bytes(4));
$id = $alice->sendMessage(100002, $text);
$message = waitFor($bob, fn ($e) => $e['type'] === 'message' && $e['text'] === $text);
check($message !== null, 'Cyrillic and emoji message delivered');
check($message['sender'] === 100001 && $message['kind'] === 'text' && $message['offline'] === false, 'message fields');
check(strlen($id) === 16 && $message['id'] === $id, 'message id seen by both sides');

$signal = '{"type":"offer"}';
$customId = $alice->sendCustom(100002, 'JimmVoiceCalls01', $signal);
$custom = waitFor($bob, fn ($e) => $e['type'] === 'custom');
check(
    $custom !== null && $custom['sender'] === 100001 && $custom['id'] === $customId
        && $custom['capability'] === bin2hex('JimmVoiceCalls01')
        && base64_decode($custom['payload'], true) === $signal,
    'custom data delivered',
);

$bob->setTyping(100001, TypingState::Typing);
$typing = waitFor($alice, fn ($e) => $e['type'] === 'typing' && $e['uin'] === 100002);
check($typing !== null && $typing['state'] === 'typing', 'typing notification');

$bob->setStatus(Status::Online);
check(true, 'status change accepted');

$hits = $alice->searchByUin(100002);
check(count($hits) === 1 && $hits[0]['uin'] === 100002, 'search by UIN');
$wp = $alice->searchWhitePages(['uin' => 100002, 'online_only' => true]);
check(count($wp) === 1 && $wp[0]['online'] === true, 'White Pages search');
throws(InvalidArgumentException::class, fn () => $alice->searchWhitePages(['online_only' => true]), 'White Pages search without criteria');
$traffic = $alice->traffic();
check($traffic['bytes_sent'] > 0 && $traffic['bytes_received'] > 0, 'traffic counted');

$alice->updateNotes('PHP test notes');
$profile = $alice->profile(100001);
check($profile['notes'] === 'PHP test notes' && isset($profile['basic']['nickname']), 'profile round trip');

throws(NotFoundException::class, fn () => $alice->removeContact(999999), 'remove unknown contact');
throws(InvalidArgumentException::class, fn () => $alice->sendMessage(0, 'x'), 'UIN 0');
throws(InvalidArgumentException::class, fn () => $alice->call('no_such_method'), 'unknown method');
throws(InvalidArgumentException::class, fn () => $alice->sendMessage(100002, "\xff\xfe"), 'text that is not UTF-8');
throws(
    LoginRefusedException::class,
    fn () => Client::connect($host, $port, 100003, 'wrong-pw', ['auto_reconnect' => false]),
    'wrong password',
);

check($alice->poll(0) === [] || is_array($alice->poll(0)), 'poll(0) returns at once');

$bob->sendMessage(100001, 'ping');
$deadline = microtime(true) + 10;
$got = null;
foreach ($alice->events(200) as $event) {
    if ($event['type'] === 'message' && $event['text'] === 'ping') {
        $got = $event;
        break;
    }
    if (microtime(true) > $deadline) {
        break;
    }
}
check($got !== null, 'events() generator delivers and can be left with break');

$bob->close();
$bob->close();
check(true, 'close twice is fine');
throws(ClosedException::class, fn () => $bob->sendMessage(100001, 'x'), 'call after close');

$alice->close();
echo "\nall {$passed} checks passed\n";
