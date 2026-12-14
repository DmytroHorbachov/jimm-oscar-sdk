<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/**
 * Base class of every error this package throws.
 *
 * Catch it to handle all errors at once, or catch a subclass such as
 * NotFoundException. `$kind` holds the error category as a string.
 */
class OscarException extends \RuntimeException
{
    /** Exception class for each error kind the native library reports. */
    private const CLASSES = [
        'network' => NetworkException::class,
        'login_refused' => LoginRefusedException::class,
        'rejected' => RejectedException::class,
        'not_found' => NotFoundException::class,
        'already_exists' => AlreadyExistsException::class,
        'invalid_argument' => InvalidArgumentException::class,
        'timeout' => TimeoutException::class,
        'not_connected' => NotConnectedException::class,
        'closed' => ClosedException::class,
        'internal' => InternalException::class,
    ];

    final public function __construct(
        public readonly string $kind,
        string $message,
        ?\Throwable $previous = null,
    ) {
        parent::__construct($message, 0, $previous);
    }

    /** @internal Builds the right subclass for an error reply. */
    public static function fromKind(string $kind, string $message): self
    {
        $class = self::CLASSES[$kind] ?? self::class;

        return new $class($kind, $message);
    }
}
