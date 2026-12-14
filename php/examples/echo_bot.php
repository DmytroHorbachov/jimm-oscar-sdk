<?php

/*
 * Echo bot: answers every message with the same text and accepts every
 * authorization request.
 *
 *   php echo_bot.php <host> <port> <uin> <password>
 *
 * Runs until Ctrl+C. Reconnects by itself after network failures.
 */

declare(strict_types=1);

require __DIR__ . '/../../vendor/autoload.php';

use Jimm\Oscar\Client;
use Jimm\Oscar\Exception\OscarException;

[, $host, $port, $uin, $password] = $argv + [null, null, null, null, null];
if ($password === null) {
    fwrite(STDERR, "usage: php echo_bot.php <host> <port> <uin> <password>\n");
    exit(2);
}

$client = Client::connect($host, (int) $port, $uin, $password, ['client_name' => 'php echo bot']);
echo "signed on as {$client->uin()}\n";

foreach ($client->events() as $event) {
    try {
        switch ($event['type']) {
            case 'message':
                echo "{$event['sender']}: {$event['text']}\n";
                $client->sendMessage($event['sender'], 'echo: ' . $event['text']);
                break;
            case 'authorization_requested':
                $client->respondAuthorization($event['uin'], true);
                echo "authorized {$event['uin']}\n";
                break;
            case 'disconnected':
                echo "disconnected: {$event['reason']}\n";
                break;
            case 'reconnecting':
                echo "reconnecting in {$event['delay_ms']} ms (attempt {$event['attempt']})\n";
                break;
            case 'connected':
                echo "connected\n";
                break;
        }
    } catch (OscarException $e) {
        // One failed reply must not stop the bot.
        fwrite(STDERR, "error ({$e->kind}): {$e->getMessage()}\n");
    }
}
