<?php

/*
 * Read-only check against a real server with one account.
 * Credentials come from the environment, never from files in git:
 *
 *   JIMM_HOST=icq.jimm.online JIMM_PORT=5193 JIMM_TLS=1 \
 *   JIMM_UIN=... JIMM_PASSWORD=... php php/tests/smoke_test.php
 *
 * Signs on, reads the contact list, own profile and a search, listens for
 * events for a few seconds and signs off. Changes nothing on the account.
 */

declare(strict_types=1);

require __DIR__ . '/../autoload.php';

use Jimm\Oscar\Client;
use Jimm\Oscar\Native;

$env = static fn (string $name): string => (string) getenv($name);
foreach (['JIMM_HOST', 'JIMM_PORT', 'JIMM_UIN', 'JIMM_PASSWORD'] as $name) {
    if ($env($name) === '') {
        fwrite(STDERR, "set {$name}\n");
        exit(2);
    }
}
$tls = in_array(strtolower($env('JIMM_TLS')), ['1', 'true', 'yes'], true);
$uin = (int) $env('JIMM_UIN');

echo 'native library ' . Native::version() . ', ' . PHP_OS_FAMILY . ' ' . php_uname('m') . ', PHP ' . PHP_VERSION . "\n";
echo "connecting to {$env('JIMM_HOST')}:{$env('JIMM_PORT')} " . ($tls ? 'with TLS' : 'without TLS') . "\n";

$started = microtime(true);
$client = Client::connect($env('JIMM_HOST'), (int) $env('JIMM_PORT'), $uin, $env('JIMM_PASSWORD'), ['tls' => $tls]);
printf("signed on in %.2f s\n", microtime(true) - $started);

$roster = $client->roster();
$online = count(array_filter($roster['contacts'], static fn ($c) => $c['presence']['online']));
printf("contact list: %d groups, %d contacts, %d online\n", count($roster['groups']), count($roster['contacts']), $online);

$profile = $client->profile($uin);
echo 'own nickname: ' . ($profile['basic']['nickname'] !== '' ? $profile['basic']['nickname'] : '(empty)') . "\n";

$hits = $client->searchByUin($uin);
echo 'search by own UIN: ' . count($hits) . " result(s)\n";

$counts = [];
$deadline = microtime(true) + 5;
while (microtime(true) < $deadline) {
    foreach ($client->poll(500) as $event) {
        $counts[$event['type']] = ($counts[$event['type']] ?? 0) + 1;
    }
}
echo 'events in 5 s: ' . ($counts === [] ? 'none' : json_encode($counts)) . "\n";

$client->close();
echo "signed off, OK\n";
