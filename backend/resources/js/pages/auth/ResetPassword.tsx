import { Head, useForm } from '@inertiajs/react';
import type { FormEvent } from 'react';

export default function ResetPassword({ token, email }: { token: string; email: string }) {
    const { data, setData, post, processing, errors } = useForm({
        token,
        email,
        password: '',
        password_confirmation: '',
    });

    function submit(e: FormEvent) {
        e.preventDefault();
        post('/reset-password');
    }

    return (
        <main style={{ maxWidth: 380, margin: '64px auto', fontFamily: 'system-ui', padding: 16 }}>
            <Head title="Reset password" />
            <h1>Reset your Riff password</h1>
            <form onSubmit={submit} style={{ display: 'grid', gap: 12 }}>
                <input type="email" value={data.email} readOnly aria-label="Email" />
                <input
                    type="password"
                    placeholder="New password"
                    autoComplete="new-password"
                    value={data.password}
                    onChange={(e) => setData('password', e.target.value)}
                />
                {errors.password && <small style={{ color: 'crimson' }}>{errors.password}</small>}
                <input
                    type="password"
                    placeholder="Confirm new password"
                    autoComplete="new-password"
                    value={data.password_confirmation}
                    onChange={(e) => setData('password_confirmation', e.target.value)}
                />
                {(errors.email || errors.token) && (
                    <small style={{ color: 'crimson' }}>{errors.email ?? errors.token}</small>
                )}
                <button type="submit" disabled={processing}>
                    {processing ? 'Saving…' : 'Reset password'}
                </button>
            </form>
        </main>
    );
}