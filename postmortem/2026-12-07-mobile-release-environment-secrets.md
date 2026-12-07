# Mobile signing credentials in automatic releases

Desktop beta.209 published successfully, but its Android and TestFlight jobs
received empty signing secrets. The reusable workflow selected the correct
GitHub deployment environments. Its caller still had to pass the secret names
explicitly for GitHub to supply the environment values.

The finalizer now passes the Android and iOS signing secret names. The existing
mobile environments still supply the values. The manual distribution entry point
continues to use the same jobs. A desktop release succeeding does not imply its
mobile jobs succeeded. Check the platform jobs and the public update channels.
