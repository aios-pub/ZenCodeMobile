## Default Permission

保活前台服务的启停权限。启动页在导航进远控页之前调用 start，
应用退出由系统/服务自回收，无需 stop。

#### This default permission set includes the following:

- `allow-keepalive-start`
- `allow-keepalive-stop`
- `allow-request-notification-permission`

## Permission Table

<table>
<tr>
<th>Identifier</th>
<th>Description</th>
</tr>


<tr>
<td>

`mobile-keepalive:allow-keepalive-start`

</td>
<td>

Enables the keepalive_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`mobile-keepalive:deny-keepalive-start`

</td>
<td>

Denies the keepalive_start command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`mobile-keepalive:allow-keepalive-stop`

</td>
<td>

Enables the keepalive_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`mobile-keepalive:deny-keepalive-stop`

</td>
<td>

Denies the keepalive_stop command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`mobile-keepalive:allow-request-notification-permission`

</td>
<td>

Enables the request_notification_permission command without any pre-configured scope.

</td>
</tr>

<tr>
<td>

`mobile-keepalive:deny-request-notification-permission`

</td>
<td>

Denies the request_notification_permission command without any pre-configured scope.

</td>
</tr>
</table>
