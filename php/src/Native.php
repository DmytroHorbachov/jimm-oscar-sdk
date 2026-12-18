<?php

declare(strict_types=1);

namespace Jimm\Oscar;

use Jimm\Oscar\Exception\InvalidArgumentException;
use Jimm\Oscar\Exception\OscarException;

/**
 * @internal Loads the Rust library through FFI and decodes its replies.
 *
 * Application code uses Client instead.
 */
final class Native
{
    private const HEADER = <<<'C'
        char *jimm_connect(const char *options);
        char *jimm_call(uint64_t handle, const char *method, const char *args);
        char *jimm_poll(uint64_t handle, uint32_t timeout_ms, uint32_t max_events);
        char *jimm_wait(uint32_t timeout_ms);
        char *jimm_close(uint64_t handle);
        void jimm_free(char *reply);
        const char *jimm_version(void);
        C;

    private static ?\FFI $ffi = null;

    /** The loaded library; loads it on first use. */
    public static function ffi(): \FFI
    {
        return self::$ffi ??= \FFI::cdef(self::HEADER, self::libraryPath());
    }

    /**
     * Path of the native library for this machine.
     *
     * Set the JIMM_OSCAR_LIB environment variable to use another build.
     */
    public static function libraryPath(): string
    {
        $override = getenv('JIMM_OSCAR_LIB');
        if (is_string($override) && $override !== '') {
            return $override;
        }

        $arch = match (strtolower(php_uname('m'))) {
            'x86_64', 'amd64' => 'x86_64',
            'aarch64', 'arm64' => 'aarch64',
            default => php_uname('m'),
        };
        [$os, $file] = match (PHP_OS_FAMILY) {
            'Linux' => ['linux', 'libjimm_oscar_c.so'],
            'Darwin' => ['macos', 'libjimm_oscar_c.dylib'],
            default => throw new \RuntimeException('jimm/oscar: ' . PHP_OS_FAMILY . ' is not supported'),
        };

        $path = dirname(__DIR__) . "/lib/{$os}-{$arch}/{$file}";
        if (!is_file($path)) {
            throw new \RuntimeException(
                "jimm/oscar: no native library for {$os}-{$arch} (looked for {$path}). "
                . 'Build it with scripts/build-php.sh or set JIMM_OSCAR_LIB.',
            );
        }

        return $path;
    }

    /** Version of the native library. */
    public static function version(): string
    {
        // FFI turns a `const char *` result into a PHP string by itself.
        return self::ffi()->jimm_version();
    }

    /** Signs on; returns ['handle' => int, 'uin' => int]. */
    public static function connect(array $options): array
    {
        return self::reply(self::ffi()->jimm_connect(self::encode($options)));
    }

    /** Runs a client method. */
    public static function call(int $handle, string $method, array $args = []): mixed
    {
        return self::reply(self::ffi()->jimm_call($handle, $method, self::encode($args)));
    }

    /** Next events. */
    public static function poll(int $handle, int $timeoutMs, int $max): array
    {
        return self::reply(self::ffi()->jimm_poll($handle, $timeoutMs, $max));
    }

    /** Signs off. */
    public static function close(int $handle): void
    {
        self::reply(self::ffi()->jimm_close($handle));
    }

    private static function encode(array $value): string
    {
        try {
            // An empty PHP array must still be a JSON object.
            return json_encode((object) $value, JSON_THROW_ON_ERROR | JSON_UNESCAPED_UNICODE);
        } catch (\JsonException $e) {
            throw new InvalidArgumentException('invalid_argument', 'cannot encode arguments: ' . $e->getMessage(), $e);
        }
    }

    /**
     * Copies a reply into PHP, frees it, and returns `ok` or throws `error`.
     *
     * @param \FFI\CData|null $ptr `char *` from the library
     */
    private static function reply(?\FFI\CData $ptr): mixed
    {
        if ($ptr === null) {
            throw new OscarException('internal', 'native library returned NULL');
        }
        try {
            $json = \FFI::string($ptr);
        } finally {
            self::ffi()->jimm_free($ptr);
        }

        $reply = json_decode($json, true, 512, JSON_THROW_ON_ERROR);
        if (array_key_exists('error', $reply)) {
            throw OscarException::fromKind($reply['error']['kind'], $reply['error']['message']);
        }

        return $reply['ok'];
    }
}
