<?php

/*
 * Autoloader for using the package without Composer, e.g. in tests:
 *   require 'php/autoload.php';
 * With Composer, vendor/autoload.php does the same.
 */

declare(strict_types=1);

spl_autoload_register(static function (string $class): void {
    $prefix = 'Jimm\\Oscar\\';
    if (str_starts_with($class, $prefix)) {
        $file = __DIR__ . '/src/' . str_replace('\\', '/', substr($class, strlen($prefix))) . '.php';
        if (is_file($file)) {
            require $file;
        }
    }
});
