import { Head } from '@inertiajs/react';

export default function ResetComplete() {
    return (
        <main style={{ maxWidth: 380, margin: '64px auto', fontFamily: 'system-ui', padding: 16 }}>
            <Head title="Password reset" />
            <h1>Password updated ✓</h1>
            <p>You've been signed out on all devices. Open the Riff app and sign in with your new password.</p>
        </main>
    );
}